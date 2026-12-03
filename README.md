![Laravel Rust Segment](banners/laravel-rust-segment.png)

# Laravel Rust Segment

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-segment?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-segment/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-segment/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-segment/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-segment?style=flat-square)](LICENSE.md)

[Segment](https://segment.com) client for [Laravel for Rust](https://laravel.com/rust):

- Tracking API: `track`, `identify`, `page`, `batch`, plus any other call through `tracking(path, body)`;
- Profile API: a user's traits and events.

Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-segment](https://github.com/jeffersongoncalves/laravel-segment).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-segment = { git = "https://github.com/jeffersongoncalves/laravel-rust-segment" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_segment::SegmentServiceProvider);
    })
```

## Configuration

| Env | Meaning |
|---|---|
| `SEGMENT_WRITE_KEY` | Source write key, needed for tracking |
| `SEGMENT_ACCESS_TOKEN` | Profile API token, needed for profile calls |
| `SEGMENT_SPACE_ID` | Default space for profile calls |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_segment::{Segment, SegmentError};
use serde_json::json;

async fn example(segment: Inject<Segment>) -> Result<(), SegmentError> {
    segment.track("Order Completed", "user-42", json!({ "total": 99.9 })).await?;
    segment.identify("user-42", json!({ "email": "taylor@example.com" })).await?;
    segment.page("user-42", Some("Pricing"), json!(null)).await?;
    segment.batch(vec![json!({ "type": "track", "userId": "user-42", "event": "Viewed" })]).await?;

    let traits = segment.profile_traits("user-42", None).await?; // SEGMENT_SPACE_ID
    let events = segment.profile_events("user-42", Some("spa_other")).await?;
    Ok(())
}
```

Empty `properties`/`traits` (`null`, `{}`) are left out of the payload. Every call returns Segment's JSON as `serde_json::Value`.

Errors:

- `Missing("write key" | "access token" | "space ID")`: the setting the call needs is empty. Nothing is sent.
- `Api { status, message, body }`: Segment refused the call (the PHP package returned the body as-is).
- `Http`: the request itself failed.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
