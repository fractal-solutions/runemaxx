use serde::{Deserialize, Serialize};
use serde_json::Value;

/// NDJSON envelope shared with `agent/protocol.ts`: one JSON object per line.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Wire {
    Req {
        id: u64,
        method: String,
        params: Value,
    },
    Res {
        id: u64,
        ok: bool,
        #[serde(default)]
        result: Value,
        #[serde(default)]
        error: Option<String>,
    },
    Evt {
        method: String,
        params: Value,
    },
}

impl Wire {
    pub fn req(id: u64, method: impl Into<String>, params: Value) -> Self {
        Wire::Req { id, method: method.into(), params }
    }

    pub fn res(id: u64, ok: bool, result: Value, error: Option<String>) -> Self {
        Wire::Res { id, ok, result, error }
    }

    #[allow(dead_code)]
    pub fn event(method: impl Into<String>, params: Value) -> Self {
        Wire::Evt { method: method.into(), params }
    }
}
