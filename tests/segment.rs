use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel_rust_segment::{Segment, SegmentConfig, SegmentError};
use serde_json::{Value, json};

fn segment() -> Segment {
    Segment::new(SegmentConfig {
        write_key: "wk".into(),
        access_token: "at".into(),
        space_id: "spa_1".into(),
    })
}

#[tokio::test]
async fn tracks_and_reads_profiles() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let http = client::fake().with("*", json!({ "success": true }));
            let segment = segment();
            segment
                .track("Signed Up", "u1", json!({ "plan": "pro" }))
                .await
                .unwrap();
            segment.identify("u1", json!({})).await.unwrap();
            segment.profile_traits("u1", None).await.unwrap();

            let sent = http.sent();
            assert_eq!(sent[0].url(), "https://api.segment.io/v1/track");
            // base64("wk:")
            assert_eq!(sent[0].header("authorization"), Some("Basic d2s6"));
            let body: Value = sent[0].json().unwrap();
            assert_eq!(
                body,
                json!({ "userId": "u1", "event": "Signed Up", "properties": { "plan": "pro" } })
            );
            let body: Value = sent[1].json().unwrap();
            assert_eq!(body, json!({ "userId": "u1" }), "empty traits are left out");
            assert_eq!(
                sent[2].url(),
                "https://profiles.segment.com/v1/spaces/spa_1/collections/users/profiles/user_id:u1/traits"
            );
        })
        .await;
}

#[tokio::test]
async fn errors() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let _http = client::fake().with(
                "*",
                client::response()
                    .status(401)
                    .json(json!({ "message": "Unauthorized" })),
            );
            let Err(SegmentError::Api {
                status, message, ..
            }) = segment().batch(vec![json!({ "type": "track" })]).await
            else {
                panic!("expected an API error");
            };
            assert_eq!((status, message.as_str()), (401, "Unauthorized"));

            let empty = Segment::new(SegmentConfig::default());
            assert!(matches!(
                empty.track("e", "u", json!(null)).await,
                Err(SegmentError::Missing("write key"))
            ));
            assert!(matches!(
                empty.profile_events("u", None).await,
                Err(SegmentError::Missing("space ID"))
            ));
        })
        .await;
}
