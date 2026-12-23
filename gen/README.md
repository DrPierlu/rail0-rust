# Code generation

`generate.rs` writes `src/types.rs` and `src/dispute_reasons.rs` from the gateway's OpenAPI:

```bash
RAIL0_SCHEMA_PATH=/path/to/openapi.json cargo run --manifest-path gen/Cargo.toml
```

By default it reads `../rail0-gateway/docs/openapi.json`. Use the spec of a released gateway.

It is a crate of its own, so that it still runs when the SDK does not compile. Everything else is written by hand: the resources, and `src/requests.rs` for the request bodies and filters.

When the API changes, run it, then follow the compiler. The run stops on what it cannot translate: a new schema goes in `SCHEMAS`, and a property the spec leaves out in `ADDED`.
