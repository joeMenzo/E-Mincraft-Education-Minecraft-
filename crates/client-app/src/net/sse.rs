//! Authenticated SSE client over `fetch` `ReadableStream` with `Last-Event-ID` support (`ADR-F05`).
//! Never passes JWTs in query strings.

use emc_core::SseEventDto;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseFrame {
    pub id: Option<String>,
    pub event: String,
    pub data: String,
}

impl SseFrame {
    pub fn parse_dto(&self) -> Result<SseEventDto, serde_json::Error> {
        serde_json::from_str(&self.data)
    }
}

/// Pure-Rust incremental SSE parser (RFC 8895 / WHATWG EventSource framing).
#[derive(Default)]
pub struct SseFrameParser {
    buffer: String,
    cur_id: Option<String>,
    cur_event: Option<String>,
    cur_data: Vec<String>,
}

impl SseFrameParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_chunk(&mut self, chunk: &str) -> Vec<SseFrame> {
        self.buffer.push_str(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let mut line = self.buffer[..pos].to_string();
            self.buffer.drain(..=pos);
            if line.ends_with('\r') {
                line.pop();
            }
            if line.is_empty() {
                if !self.cur_data.is_empty() {
                    let frame = SseFrame {
                        id: self.cur_id.take(),
                        event: self
                            .cur_event
                            .take()
                            .unwrap_or_else(|| "message".to_string()),
                        data: self.cur_data.join("\n"),
                    };
                    self.cur_data.clear();
                    out.push(frame);
                } else {
                    self.cur_event = None;
                }
                continue;
            }
            if line.starts_with(':') {
                // Keep-alive comment (`: ping`)
                continue;
            }
            let (field, value) = match line.split_once(':') {
                Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
                None => (line.as_str(), ""),
            };
            match field {
                "id" => self.cur_id = Some(value.to_string()),
                "event" => self.cur_event = Some(value.to_string()),
                "data" => self.cur_data.push(value.to_string()),
                _ => {}
            }
        }
        out
    }
}

/// Streams authenticated SSE frames from `url` using `web_sys::fetch` + `ReadableStreamDefaultReader`.
/// Supports `Authorization: Bearer <jwt>`, `Last-Event-ID`, and clean `AbortSignal` teardown.
#[cfg(target_arch = "wasm32")]
pub async fn stream_authenticated_sse<F>(
    url: &str,
    bearer_token: Option<&str>,
    last_event_id: Option<&str>,
    abort_signal: Option<&web_sys::AbortSignal>,
    mut on_frame: F,
) -> Result<(), String>
where
    F: FnMut(SseFrame),
{
    if crate::net::local_backend::is_local_wasm_mode() {
        return crate::net::local_backend::stream_build_events(url, on_frame).await;
    }

    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or_else(|| "window unavailable".to_string())?;
    let opts = web_sys::RequestInit::new();
    opts.set_method("GET");
    if let Some(sig) = abort_signal {
        opts.set_signal(Some(sig));
    }
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    let _ = headers.set("Accept", "text/event-stream");
    if let Some(tok) = bearer_token {
        let _ = headers.set("Authorization", &format!("Bearer {tok}"));
    }
    if let Some(id) = last_event_id {
        let _ = headers.set("Last-Event-ID", id);
    }
    opts.set_headers(&headers);

    let req = web_sys::Request::new_with_str_and_init(url, &opts).map_err(|e| format!("{e:?}"))?;
    let resp_val = JsFuture::from(window.fetch_with_request(&req))
        .await
        .map_err(|e| format!("SSE fetch failed: {e:?}"))?;
    let resp: web_sys::Response = resp_val
        .dyn_into()
        .map_err(|_| "invalid Response".to_string())?;
    if !resp.ok() {
        return Err(format!("SSE HTTP {}", resp.status()));
    }

    let body = resp.body().ok_or_else(|| "SSE body missing".to_string())?;
    let reader: web_sys::ReadableStreamDefaultReader = body
        .get_reader()
        .dyn_into()
        .map_err(|_| "failed to obtain stream reader".to_string())?;
    let decoder = web_sys::TextDecoder::new().map_err(|e| format!("{e:?}"))?;
    let mut parser = SseFrameParser::new();

    loop {
        let chunk_val = JsFuture::from(reader.read())
            .await
            .map_err(|e| format!("SSE read error: {e:?}"))?;
        let done = js_sys::Reflect::get(&chunk_val, &"done".into())
            .ok()
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if done {
            break;
        }
        if let Ok(val) = js_sys::Reflect::get(&chunk_val, &"value".into()) {
            if let Ok(u8_arr) = val.dyn_into::<js_sys::Uint8Array>() {
                let bytes = u8_arr.to_vec();
                if let Ok(text) = decoder.decode_with_u8_array(&bytes) {
                    for frame in parser.push_chunk(&text) {
                        on_frame(frame);
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn stream_authenticated_sse<F>(
    _url: &str,
    _bearer_token: Option<&str>,
    _last_event_id: Option<&str>,
    _abort_signal: Option<&web_sys::AbortSignal>,
    _on_frame: F,
) -> Result<(), String>
where
    F: FnMut(SseFrame),
{
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sse_parser_handles_split_chunks_and_heartbeats() {
        let mut parser = SseFrameParser::new();
        let part1 = ": ping\n\nid: ev-1\nevent: stage_progress\ndata: {\"event_id\":\"ev-1\",";
        let part2 = "\"stage\":4,\"progress_pct\":40}\n\nid: ev-2\nevent: spawn_ready\ndata: {\"event_id\":\"ev-2\",\"world_id\":\"w_123\"}\n\n";

        assert!(parser.push_chunk(part1).is_empty());
        let frames = parser.push_chunk(part2);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].event, "stage_progress");
        assert_eq!(frames[0].id.as_deref(), Some("ev-1"));
        let dto0 = frames[0].parse_dto().expect("valid stage_progress dto");
        assert_eq!(dto0.stage, Some(4));
        assert_eq!(dto0.progress_pct, Some(40));

        assert_eq!(frames[1].event, "spawn_ready");
        let dto1 = frames[1].parse_dto().expect("valid spawn_ready dto");
        assert_eq!(dto1.world_id.as_deref(), Some("w_123"));
    }
}
