//! *(VERA, Warpzone fork)* A spectator's load of a running match
//! (`app::warpzone::watch`): loads within [`with_running_state_kept`] keep
//! what a player's load resets or rebuilds as gamemd does (the PlanMgr, the
//! Scenario RNG's cursor, the Tiberium growth and spread queues), so the
//! spectator goes on exactly as the host, which never reloaded, does.

thread_local! {
    static KEEP_RUNNING_STATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Loads within `f` keep the running state.
pub fn with_running_state_kept<T>(f: impl FnOnce() -> T) -> T {
    KEEP_RUNNING_STATE.with(|keep| keep.set(true));
    let result = f();
    KEEP_RUNNING_STATE.with(|keep| keep.set(false));
    result
}

/// Whether the current load is a spectator's ([`with_running_state_kept`]).
pub fn running_state_kept() -> bool {
    KEEP_RUNNING_STATE.with(std::cell::Cell::get)
}
