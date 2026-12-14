//! Saved Sync identity metadata and credential presence. This HTTP listener gates
//! login mutation until confidential computer entry has an approved transport;
//! native Store profile transactions remain authoritative. Never return the key.

use std::sync::Arc;

use serde_json::{Value, json};

use super::http::{Body, Response};
use super::upload::{ActivitySink, err};
use crate::store::Store;
pub struct ProgressSync {
    store: Store,
    _activity: Arc<dyn ActivitySink>,
}

impl ProgressSync {
    pub fn new(store: Store, activity: Arc<dyn ActivitySink>) -> Self {
        Self { store, _activity: activity }
    }

    /// `GET /api/sync`
    pub fn get(&self) -> Response {
        Response::json(200, &self.state())
    }

    /// `PUT /api/sync`: each field given replaces the saved one; an empty
    /// address or username clears it.
    pub fn update(&self, body: &mut Body<'_>) -> Response {
        if self.store.live_data_edited() {
            return Response::json(
                409,
                &json!({
                    "error": format!("Restart Verso to apply your edits first: tap Done on the {}.", crate::platform::device_name()),
                    "restart": true,
                }),
            );
        }
        let _ = body;
        // No confidential browser-to-device channel exists in this HTTP owner.
        // Preserve the native profile transaction; never inherit a login remotely.
        err(403, "Computer login entry is unavailable over unencrypted HTTP. Edit the profile on the device.")
    }

    fn state(&self) -> Value {
        let sync = self.store.sync_profile_state();
        json!({
            "credential_entry_available": false,
            "revision": sync.revision,
            "on": sync.on,
            "preset": sync.preset,
            "address": sync.address,
            "address_needs_recovery": sync.address_needs_recovery,
            "username": sync.username,
            "has_password": sync.has_password,
            "restart": self.store.live_data_edited(),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::transfer::translate::tests::Env;
    use serde_json::json;

    #[test]
    fn http_login_mutations_are_gated_and_never_replace_the_saved_profile() {
        let env = Env::new();
        use crate::store::credentials::{KeyChange, SyncProfileEdit};
        env.store
            .save_sync_profile(
                0,
                SyncProfileEdit {
                    preset: crate::sync::Preset::Other,
                    address: "https://synthetic.invalid".into(),
                    username: "synthetic-reader".into(),
                    password: KeyChange::Replace("秘密 synthetic".into()),
                },
            )
            .unwrap();
        let committed = env.store.settings().progress_sync;
        let (status, state) = env.get("/api/sync");
        assert_eq!(status, 200);
        assert_eq!(state["credential_entry_available"], false);
        assert_eq!(state["has_password"], true);
        assert!(state.get("key").is_none() && state.get("password").is_none());
        assert!(!state.to_string().contains(&committed.key));
        for payload in [
            json!({"address":"https://other.invalid"}),
            json!({"username":"other"}),
            json!({"password":"synthetic-new"}),
            json!({"password":""}),
        ] {
            let (status, body) = env.put("/api/sync", payload);
            assert_eq!(status, 403);
            assert!(body.get("password").is_none());
            assert_eq!(env.store.settings().progress_sync, committed);
        }
        assert!(env.store.sync_started().is_none());
        env.store.note_live_data_edit();
        assert_eq!(env.put("/api/sync", json!({"username":"other"})).0, 409);
    }
}
