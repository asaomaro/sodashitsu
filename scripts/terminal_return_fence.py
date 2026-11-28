"""Owned-child Linux syscall fence for the real terminal return experiment.

The proxy owns waitpid while active and must keep draining its PTY master.
This module only observes tracee registers/memory; input is sent through the PTY.
"""
import ctypes as c
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import signal
import struct
import time

_PTRACE_ATTACH = 16
_PTRACE_DETACH = 17
_PTRACE_SYSCALL = 24
_PTRACE_SETOPTIONS = 0x4200
_PTRACE_GET_SYSCALL_INFO = 0x420e
_WALL = 0x40000000
_FIONREAD = 0x541b
_MAX_BUFFER = 1024 * 1024


class _Info(c.Structure):
    _fields_ = [('op', c.c_ubyte), ('pad', c.c_ubyte * 3),
                ('arch', c.c_uint32), ('ip', c.c_uint64), ('sp', c.c_uint64),
                ('nr', c.c_uint64), ('args', c.c_uint64 * 6)]


_libc = c.CDLL(None, use_errno=True)
_libc.ptrace.argtypes = [c.c_ulong, c.c_ulong, c.c_void_p, c.c_void_p]
_libc.ptrace.restype = c.c_long


def _trace(request, pid, address=0, data=0):
    result = _libc.ptrace(request, pid, c.c_void_p(address), data)
    if result == -1:
        error = c.get_errno()
        raise OSError(error, os.strerror(error))
    return result


def _identity(pid):
    # The process name may contain spaces and parentheses.
    stat = Path(f'/proc/{pid}/stat').read_text()
    fields = stat[stat.rfind(')') + 2:].split()
    return int(fields[1]), int(fields[19])  # parent, starttime


def _dev(st):
    return st.st_dev, st.st_ino, st.st_rdev


class ReturnTrace:
    def __init__(self, child, master_fd, slave_fd, old, fresh, expected_exe, evidence):
        if platform.system() != 'Linux' or platform.machine() != 'x86_64':
            raise RuntimeError('return trace requires Linux x86-64')
        self.child, self.pid = child, child.pid
        self.master, self.slave = master_fd, slave_fd
        self.old, self.fresh = bytes(old), bytes(fresh)
        self.exe, self.evidence = Path(expected_exe).resolve(), Path(evidence)
        self.tty = _dev(os.fstat(slave_fd))
        self.parent, self.starttime = _identity(self.pid)
        if self.parent != os.getpid() or Path(f'/proc/{self.pid}/exe').resolve() != self.exe:
            raise RuntimeError('trace target is not the expected owned child')
        self.active = self.done = self.armed = False
        self.cleanup = None
        self.arch = None
        self.error = None
        self._stopped = False
        self._phase = 'new'
        self._entry = None
        self._old_read = bytearray()
        self._last_pending = None
        self._fionreads = 0
        self._events = []
        self._deadline = None
        self._header_deadline = None

    def _verify(self):
        if _identity(self.pid) != (os.getpid(), self.starttime):
            raise RuntimeError('owned child identity changed')
        if Path(f'/proc/{self.pid}/exe').resolve() != self.exe:
            raise RuntimeError('owned child executable changed')
        if _dev(os.fstat(self.slave)) != self.tty:
            raise RuntimeError('private tty changed')

    def _is_tty(self, fd):
        try:
            return _dev(os.stat(f'/proc/{self.pid}/fd/{fd}')) == self.tty
        except FileNotFoundError:
            return False

    def _memory(self, address, length):
        if length > _MAX_BUFFER:
            raise RuntimeError('tracee buffer exceeds 1 MiB')
        with open(f'/proc/{self.pid}/mem', 'rb', buffering=0) as memory:
            data = os.pread(memory.fileno(), length, address)
        if len(data) != length:
            raise RuntimeError('short tracee memory read')
        return data

    def _pending(self):
        return struct.unpack('i', fcntl.ioctl(self.slave, _FIONREAD, struct.pack('i', 0)))[0]

    def _inject(self, data):
        if os.write(self.master, data) != len(data):
            raise RuntimeError('partial input injection')

    def _event(self, event, **fields):
        self._events.append({'event': event, 'monotonic': time.monotonic(), **fields})

    def _save(self):
        record = {'pid': self.pid, 'exe': str(self.exe), 'starttime': self.starttime,
                  'tty_identity': self.tty, 'arch': self.arch,
                  'old_hex': self.old.hex(), 'old_len': len(self.old),
                  'fresh_hex': self.fresh.hex(), 'fresh_len': len(self.fresh),
                  'cleanup': self.cleanup, 'phase': self._phase, 'done': self.done,
                  'error': str(self.error) if self.error else None,
                  'old_read_hex': self._old_read.hex(), 'last_pending': self._last_pending,
                  'fionread_count': self._fionreads, 'events': self._events}
        self.evidence.write_text(json.dumps(record, indent=2) + '\n')

    def start(self):
        if self._phase != 'new':
            raise RuntimeError('trace already started')
        self._verify()
        _trace(_PTRACE_ATTACH, self.pid)
        self.active = True
        self._phase = 'attach'
        self._deadline = time.monotonic() + 10

    def _resume(self, sig=0):
        _trace(_PTRACE_SYSCALL, self.pid, data=sig)
        self._stopped = False

    def _entry_stop(self, info):
        nr, args = info.nr, tuple(info.args)
        tty = nr in (0, 1, 16) and self._is_tty(args[0])
        is_pending = tty and nr == 16 and args[1] == _FIONREAD
        if self._phase == 'after_pending' and not is_pending:
            if tty and nr == 1:
                raise RuntimeError('unexpected tty write after FIONREAD')
            if bytes(self._old_read) != self.old[:len(self._old_read)]:
                raise RuntimeError('old input read is not a prefix')
            if len(self._old_read) + self._last_pending != len(self.old):
                raise RuntimeError('old read and pending do not account for input')
            self._event('next_entry', fd=args[0] if tty else None, syscall=nr, requested=args[2] if tty and nr in (0, 1) else None, result=None)
            self._inject(self.fresh)
            self._event('fresh_injected', fd=self.master, requested=len(self.fresh), result=len(self.fresh))
            self._phase = 'fresh_arrival'
            return
        self._entry = (nr, args, tty, is_pending)
        if self._phase == 'waiting_header' and tty and nr == 1:
            data = self._memory(args[1], args[2])
            if 'LIVE…'.encode() in data:
                self._header_deadline = time.monotonic() + .450
                self._event('header_entry', fd=args[0], requested=args[2], result=None, hex=data.hex(), sha256=hashlib.sha256(data).hexdigest())
                self._inject(self.old)
                self._phase = 'old_arrival'
                return
        self._resume()

    def _exit_stop(self, info):
        if self._entry is None:
            self._resume()
            return
        nr, args, tty, is_pending = self._entry
        self._entry = None
        # EXIT union begins at the same offset as entry.nr, as signed long.
        result = c.c_int64(info.nr).value
        if self._phase in ('tracking', 'after_pending') and tty:
            if nr == 1 and result > 0:
                data = self._memory(args[1], min(result, args[2]))
                self._event('write', fd=args[0], requested=args[2], result=result, hex=data.hex())
            elif nr == 0 and result > 0:
                data = self._memory(args[1], min(result, args[2]))
                self._old_read.extend(data)
                self._event('read', fd=args[0], requested=args[2], result=result, hex=data.hex())
            elif is_pending and result == 0:
                value = struct.unpack('i', self._memory(args[2], 4))[0]
                self._last_pending = value
                self._fionreads += 1
                self._event('fionread', fd=args[0], requested=_FIONREAD, result=result, pending=value)
                self._phase = 'after_pending'
        self._resume()

    def tick(self):
        if not self.active:
            return
        try:
            self._verify()
            now = time.monotonic()
            if now > (self._header_deadline or self._deadline):
                raise TimeoutError('return trace deadline exceeded')
            if self._phase in ('old_arrival', 'fresh_arrival'):
                pending = self._pending()
                expected = len(self.old) if self._phase == 'old_arrival' else self._last_pending + len(self.fresh)
                if pending > expected:
                    raise RuntimeError('unexpected private tty input')
                if pending == expected:
                    if self._phase == 'old_arrival':
                        self._event('old_arrived', fd=self.slave, requested=len(self.old), result=pending)
                        self._phase = 'tracking'
                        self._resume()
                    else:
                        self._event('fresh_arrived', fd=self.slave, requested=expected, result=pending)
                        _trace(_PTRACE_DETACH, self.pid)
                        self._stopped = self.active = False
                        self._event('detach', fd=None, requested=None, result=0)
                        self.done = True
                        self._phase = 'done'
                        self._save()
                return
            pid, status = os.waitpid(self.pid, os.WNOHANG | _WALL)
            if not pid:
                return
            if os.WIFEXITED(status) or os.WIFSIGNALED(status):
                self.child.returncode = os.waitstatus_to_exitcode(status)
                self.active = False
                raise RuntimeError('tracee exited before fence completed')
            if not os.WIFSTOPPED(status):
                raise RuntimeError('unexpected wait status')
            self._stopped = True
            sig = os.WSTOPSIG(status)
            if self._phase == 'attach':
                _trace(_PTRACE_SETOPTIONS, self.pid, data=1)
                self._phase = 'waiting_header'
                self._resume()
                self.armed = True
            elif sig == (signal.SIGTRAP | 0x80):
                info = _Info()
                _trace(_PTRACE_GET_SYSCALL_INFO, self.pid, c.sizeof(info), c.byref(info))
                self.arch = info.arch
                if info.arch != 0xc000003e:
                    raise RuntimeError('unexpected syscall architecture')
                if info.op == 1:
                    self._entry_stop(info)
                elif info.op == 2:
                    self._exit_stop(info)
                else:
                    raise RuntimeError('unexpected syscall stop')
            else:
                self._resume(sig)
        except Exception as exc:
            self.error = exc
            if self.active:
                try:
                    pid, status = os.waitpid(self.pid, os.WNOHANG | _WALL)
                    if pid and (os.WIFEXITED(status) or os.WIFSIGNALED(status)):
                        self.child.returncode = os.waitstatus_to_exitcode(status)
                        self.active = False
                        self.cleanup = {'ok': True, 'exited': self.child.returncode}
                    elif pid and os.WIFSTOPPED(status):
                        self._stopped = True
                except ChildProcessError:
                    pass
            try:
                self.close()
            except Exception as cleanup_exc:
                self.cleanup = {'ok': False, 'error': str(cleanup_exc)}
            self._save()

    def close(self):
        if not self.active:
            return
        sent_stop = False
        try:
            self._verify()
            if not self._stopped:
                os.kill(self.pid, signal.SIGSTOP)
                sent_stop = True
                deadline = time.monotonic() + 1
                while time.monotonic() < deadline:
                    pid, status = os.waitpid(self.pid, os.WNOHANG | _WALL)
                    if pid:
                        if os.WIFSTOPPED(status):
                            self._stopped = True
                        elif os.WIFEXITED(status) or os.WIFSIGNALED(status):
                            self.child.returncode = os.waitstatus_to_exitcode(status)
                        break
            if self._stopped:
                _trace(_PTRACE_DETACH, self.pid)
                self._stopped = False
                if sent_stop:
                    self._verify()
                    os.kill(self.pid, signal.SIGCONT)
                self.cleanup = {'ok': True, 'sigcont': sent_stop}
            elif self.child.returncode is not None:
                self.cleanup = {'ok': True, 'exited': self.child.returncode}
            else:
                raise RuntimeError('could not stop owned tracee for detach')
        except Exception as exc:
            self.cleanup = {'ok': False, 'error': str(exc)}
            raise
        finally:
            self.active = False
            self._save()
