//! Presence/tier-only Translate API and authenticated revision-checked provider
//! changes/removal. New credential entry is gated because this listener is HTTP;
//! the on-device editor owns replacement. Stored keys and suffixes never return.

use std::sync::Arc;

use serde_json::{Value, json};

use super::Activity;
use super::http::{Body, Response};
use super::upload::{ActivitySink, err, read_json};
use crate::store::credentials::KeyChange;
use crate::store::{Store, TranslateProvider};

const MAX_BODY: usize = 1024;

pub struct Translate {
    store: Store,
    activity: Arc<dyn ActivitySink>,
}

impl Translate {
    pub fn new(store: Store, activity: Arc<dyn ActivitySink>) -> Self {
        Self { store, activity }
    }

    /// `GET /api/translate`
    pub fn get(&self) -> Response {
        Response::json(200, &self.state())
    }

    /// `PUT /api/translate`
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
        #[derive(serde::Deserialize)]
        struct Update {
            provider: Option<TranslateProvider>,
            api_key: Option<String>,
            revision: Option<u64>,
        }
        let update: Update = match read_json(body, MAX_BODY, "Invalid JSON body.") {
            Ok(update) => update,
            Err(response) => return response,
        };
        // This listener is HTTP. Pairing and CSRF checks authenticate callers,
        // but cannot protect a newly entered credential on the network.
        if update.api_key.as_ref().is_some_and(|key| !key.is_empty()) {
            return err(403, "Computer key entry is unavailable over unencrypted HTTP. Enter the key on the device.");
        }
        let Some(revision) = update.revision else {
            return err(409, "Reload translation settings before saving.");
        };
        let key = if update.api_key.is_some() { KeyChange::Remove } else { KeyChange::Keep };
        if self.store.save_translation(revision, update.provider, key).is_err() {
            return err(409, "Couldn't save. Reload settings; restart if the storage outcome is unknown.");
        }
        self.activity.push(Activity::Setting { label: "Translation settings saved".into() });
        Response::json(200, &self.state())
    }

    fn state(&self) -> Value {
        let state = self.store.translation_state();
        json!({ "provider": state.provider, "has_key": state.tier.is_some(),
            "key_tier": state.tier.map(|tier| tier.as_str()), "revision": state.revision,
            "credential_entry_available": false, "restart": self.store.live_data_edited() })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::transfer::api::{Api, Context};
    use crate::transfer::auth::Auth;
    use crate::transfer::progress_sync::ProgressSync;
    use crate::transfer::server::{Server, Timeouts};
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;
    use std::time::Duration;

    #[derive(Default)]
    pub(crate) struct Recorded(pub Mutex<Vec<Activity>>);

    impl ActivitySink for Recorded {
        fn begin_receiving(&self, _name: String) -> u64 {
            0
        }
        fn finish_receiving(&self, _id: u64, _received: Option<Activity>) {}
        fn push(&self, activity: Activity) {
            self.0.lock().unwrap().push(activity);
        }
    }

    /// A web app with the Translate and Sync tabs, signed in.
    pub(crate) struct Env {
        _dir: tempfile::TempDir,
        pub store: Store,
        server: Server,
        cookie: String,
        pub activity: Arc<Recorded>,
    }

    impl Env {
        pub fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path().join("data"));
            let activity = Arc::new(Recorded::default());
            let translate = Translate::new(store.clone(), activity.clone());
            let progress_sync = ProgressSync::new(store.clone(), activity.clone());
            let api = Arc::new(Api::new(
                Auth::with_code("4827".into()),
                Context {
                    port: 80,
                    names: Box::new(|| vec!["verso.local".into()]),
                    status: Box::new(|| json!({})),
                    changed: Box::new(|| {}),
                    books: None,
                    dictionaries: None,
                    files: None,
                    translate: Some(translate),
                    progress_sync: Some(progress_sync),
                },
            ));
            let server = Server::start("127.0.0.1:0".parse().unwrap(), api, Timeouts::default()).unwrap();
            let mut env = Self { _dir: dir, store, server, cookie: String::new(), activity };
            let (status, head, _) = env
                .raw("POST /api/login HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n", r#"{"code":"4827"}"#);
            assert_eq!(status, 200);
            env.cookie =
                head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().into();
            env
        }

        fn raw(&self, head: &str, body: &str) -> (u16, String, String) {
            let mut stream = TcpStream::connect(self.server.addr()).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let req = format!("{head}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            stream.write_all(req.as_bytes()).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            let (h, b) = resp.split_once("\r\n\r\n").unwrap();
            (h[9..12].parse().unwrap(), h.to_owned(), b.to_owned())
        }

        pub fn get(&self, path: &str) -> (u16, Value) {
            let head = format!("GET {path} HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\n", self.cookie);
            let (code, _, body) = self.raw(&head, "");
            (code, serde_json::from_str(&body).unwrap())
        }

        pub fn put(&self, path: &str, payload: Value) -> (u16, Value) {
            let head = format!(
                "PUT {path} HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\nX-Verso-Request: 1\r\n",
                self.cookie
            );
            let (code, _, body) = self.raw(&head, &payload.to_string());
            (code, serde_json::from_str(&body).unwrap())
        }
    }

    #[test]
    fn http_credentials_are_gated_and_presence_mutations_are_authenticated_and_revision_checked() {
        let env = Env::new();
        let (status, body) = env.get("/api/translate");
        assert_eq!(status, 200);
        assert_eq!(body["credential_entry_available"], false);
        assert_eq!(body["has_key"], false);
        for key in ["a", "synthetic:fx", "quoted\"key", "秘密", " spaced key "] {
            let (status, body) = env.put("/api/translate", json!({"api_key":key,"revision":0}));
            assert_eq!(status, 403);
            assert!(body.get("api_key").is_none());
            assert!(env.store.settings().deepl_api_key.is_none());
        }
        env.store
            .save_translation(0, Some(TranslateProvider::DeepL), KeyChange::Replace("synthetic-old:fx".into()))
            .unwrap();
        let before = env.get("/api/translate").1;
        assert_eq!(before["key_tier"], "free");
        assert!(before.get("key_hint").is_none());
        assert!(!before.to_string().contains("synthetic-old"));
        let stale = before["revision"].as_u64().unwrap();
        env.store.save_translation(stale, None, KeyChange::Replace("s".into())).unwrap();
        assert_eq!(env.put("/api/translate", json!({"api_key":"","revision":stale})).0, 409);
        let current = env.store.settings_saves();
        let (status, _, _) = env.raw(
            "PUT /api/translate HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n",
            &json!({"api_key":"","revision":current}).to_string(),
        );
        assert_eq!(status, 401);
        let head = format!("PUT /api/translate HTTP/1.1\r\nHost: verso.local\r\nCookie: {}\r\n", env.cookie);
        assert_eq!(env.raw(&head, &json!({"api_key":"","revision":current}).to_string()).0, 403);
        assert_eq!(env.store.settings().deepl_api_key.as_deref(), Some("s"));
        let (status, body) = env.put("/api/translate", json!({"provider":"google","revision":current}));
        assert_eq!(status, 200);
        assert_eq!(body["has_key"], true, "provider switch keeps the stored key");
        let (status, body) = env.put("/api/translate", json!({"api_key":"","revision":body["revision"]}));
        assert_eq!(status, 200);
        assert_eq!(body["has_key"], false);
        assert_eq!(env.store.settings().translate_provider, TranslateProvider::Google);
        assert!(!env.activity.0.lock().unwrap().is_empty());
        env.store.note_live_data_edit();
        assert_eq!(env.put("/api/translate", json!({"provider":"deepl","revision":body["revision"]})).0, 409);
    }
}
