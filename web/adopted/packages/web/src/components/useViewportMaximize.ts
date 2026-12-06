import { onBeforeUnmount, ref, watch, type Ref } from "vue";

/** Keep the same DOM (including live iframes) while escaping ancestor clipping. */
export function useViewportMaximize(surface: Ref<HTMLElement | undefined>) {
  const maximized = ref(false);
  function hide() {
    const el = surface.value;
    if (typeof el?.hidePopover === "function" && el.hasAttribute("popover") && el.matches(":popover-open")) el.hidePopover();
  }
  watch(
    maximized,
    (value) => {
      const el = surface.value;
      if (!value) { hide(); return; }
      // Run after Vue patches the popover attribute, and only for this still-current surface.
      if (maximized.value && el && surface.value === el && el.isConnected &&
          el.getAttribute("popover") === "manual" && typeof el.showPopover === "function" && !el.matches(":popover-open")) {
        el.showPopover();
      }
    },
    { flush: "post" },
  );
  onBeforeUnmount(hide);
  return maximized;
}
