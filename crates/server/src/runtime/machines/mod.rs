//! A-side machine ownership. Producers are connected to startup in T7.
#![allow(dead_code)] // Intermediate T1..T6 producers; remove at actual startup in T7.
mod catalog;
mod link;
mod manager;
mod operations;
mod scope;
mod ssh;
