// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
    fn notify(&self, _title: &str, _body: &str) {}
}

#[derive(Clone)]
pub struct Events(pub Arc<dyn EventSink>);

impl Events {
    pub fn emit<T: Serialize>(&self, event: &str, payload: &T) {
        match serde_json::to_value(payload) {
            Ok(v) => self.0.emit(event, v),
            Err(e) => tracing::error!("could not serialise event {event}: {e}"),
        }
    }
    pub fn notify(&self, title: &str, body: &str) {
        self.0.notify(title, body)
    }
}

pub struct NullSink;
impl EventSink for NullSink {
    fn emit(&self, _: &str, _: Value) {}
}
