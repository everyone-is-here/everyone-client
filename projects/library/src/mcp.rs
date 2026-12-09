use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use crate::client::Client;
use crate::events::{Event, KIND_INSPECT, KIND_SEARCH_OBJECTS};
use crate::settings::{ObjectSearch, SearchQuery};

const DEFAULT_PORT: u16 = 43961;
const ENGINE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub struct Status {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub error: String,
}

impl Status {
    fn new() -> Self {
        Self {
            enabled: false,
            running: false,
            port: DEFAULT_PORT,
            error: String::new(),
        }
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/mcp", self.port)
    }
}

struct Pending {
    kind: i32,
    search: Option<ObjectSearch>,
    response: Mutex<Option<std::result::Result<String, String>>>,
    ready: Condvar,
}

struct Registry {
    next_id: AtomicI32,
    pending: Mutex<HashMap<i32, Arc<Pending>>>,
}

impl Registry {
    fn new() -> Self {
        Self {
            next_id: AtomicI32::new(1),
            pending: Mutex::new(HashMap::new()),
        }
    }
}

struct Server {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

static CLIENT: OnceLock<Arc<Client>> = OnceLock::new();
static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();
static REGISTRY: OnceLock<Registry> = OnceLock::new();
static SERVER: OnceLock<Mutex<Option<Server>>> = OnceLock::new();

fn registry() -> &'static Registry {
    REGISTRY.get_or_init(Registry::new)
}

fn status_lock() -> std::sync::MutexGuard<'static, Status> {
    STATUS
        .get_or_init(|| Mutex::new(Status::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn server_lock() -> std::sync::MutexGuard<'static, Option<Server>> {
    SERVER
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn init(client: Arc<Client>) {
    let _ = CLIENT.set(Arc::clone(&client));
    let mcp = crate::global_settings::get().mcp;
    {
        let mut status = status_lock();
        status.enabled = mcp.enabled;
        status.port = mcp.port;
    }
    if mcp.enabled {
        start(mcp.port);
    }
    refresh_overlay();
}

pub fn set_enabled(client: &Client, enabled: bool) {
    let port = crate::global_settings::get().mcp.port;
    crate::global_settings::update(&client.config, |global| {
        global.mcp.enabled = enabled;
    });
    {
        let mut status = status_lock();
        status.enabled = enabled;
        status.port = port;
    }
    if enabled {
        start(port);
    } else {
        stop();
    }
    refresh_overlay();
}

fn start(port: u16) {
    stop();

    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) => {
            log::warn!("Failed to start MCP server on port {port}: {error}");
            let mut status = status_lock();
            status.running = false;
            status.error = format!("Failed to listen on 127.0.0.1:{port}: {error}");
            drop(status);
            refresh_overlay();
            return;
        }
    };
    if let Err(error) = listener.set_nonblocking(true) {
        log::warn!("Failed to configure MCP listener: {error}");
    }

    let Some(client) = CLIENT.get().cloned() else {
        return;
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let thread = thread::spawn(move || {
        while !stop_thread.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let client = Arc::clone(&client);
                    thread::spawn(move || handle_connection(stream, client));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) => {
                    log::warn!("MCP listener stopped: {error}");
                    let mut status = status_lock();
                    status.running = false;
                    status.error = format!("MCP listener stopped: {error}");
                    drop(status);
                    refresh_overlay();
                    break;
                }
            }
        }
    });

    *server_lock() = Some(Server {
        stop,
        thread: Some(thread),
    });

    {
        let mut status = status_lock();
        status.enabled = true;
        status.running = true;
        status.port = port;
        status.error.clear();
    }
    log::info!("MCP server listening on http://127.0.0.1:{port}/mcp");
    refresh_overlay();
}

fn stop() {
    let server = server_lock().take();
    if let Some(mut server) = server {
        server.stop.store(true, Ordering::Release);
        if let Some(thread) = server.thread.take() {
            let _ = thread.join();
        }
    }
    {
        let mut status = status_lock();
        status.running = false;
    }
    refresh_overlay();
}

fn refresh_overlay() {
    #[cfg(feature = "overlay")]
    crate::overlay::refresh_mcp();
}

fn handle_connection(mut stream: TcpStream, client: Arc<Client>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if buffer.len() > MAX_HEADER_BYTES {
            write_response(&mut stream, 413, "Payload Too Large", "");
            return;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if let Some(position) = find_header_end(&buffer) {
                    break position;
                }
            }
            Err(_) => return,
        }
    };

    let header_text = match std::str::from_utf8(&buffer[..header_end]) {
        Ok(text) => text,
        Err(_) => {
            write_response(&mut stream, 400, "Bad Request", "");
            return;
        }
    };
    let mut lines = header_text.split("\r\n");
    let Some(request_line) = lines.next() else {
        write_response(&mut stream, 400, "Bad Request", "");
        return;
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let port = status_lock().port;

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    if !host_allowed(headers.get("host"), port) {
        write_response(&mut stream, 403, "Forbidden", "");
        return;
    }
    if let Some(origin) = headers.get("origin")
        && !origin_allowed(origin)
    {
        write_response(&mut stream, 403, "Forbidden", "");
        return;
    }

    if path != "/mcp" && path != "/mcp/" {
        write_response(&mut stream, 404, "Not Found", "");
        return;
    }
    if method != "POST" {
        write_response(&mut stream, 405, "Method Not Allowed", "");
        return;
    }
    let content_type = headers
        .get("content-type")
        .map_or("", String::as_str)
        .to_ascii_lowercase();
    if !content_type.starts_with("application/json") {
        write_response(&mut stream, 415, "Unsupported Media Type", "");
        return;
    }

    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    if content_length > MAX_BODY_BYTES {
        write_response(&mut stream, 413, "Payload Too Large", "");
        return;
    }

    let body_start = header_end + 4;
    let mut body = buffer.get(body_start..).unwrap_or_default().to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => body.extend_from_slice(&chunk[..read]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);

    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => {
            write_json(
                &mut stream,
                400,
                "Bad Request",
                &json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {error}") }
                }),
            );
            return;
        }
    };

    let (response, has_response) = handle_message(message, &client);
    if has_response {
        write_json(&mut stream, 200, "OK", &response);
    } else {
        write_response(&mut stream, 202, "Accepted", "");
    }
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn host_allowed(host: Option<&String>, port: u16) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let (name, host_port) = host
        .rsplit_once(':')
        .map_or((host.as_str(), None), |(name, value)| (name, Some(value)));
    if name != "127.0.0.1" && name != "localhost" {
        return false;
    }
    host_port.is_none_or(|value| value.parse::<u16>().is_ok_and(|value| value == port))
}

fn origin_allowed(origin: &str) -> bool {
    let origin = origin.to_ascii_lowercase();
    let local = origin.strip_prefix("http://").unwrap_or(&origin);
    local == "127.0.0.1"
        || local == "localhost"
        || local
            .strip_prefix("127.0.0.1:")
            .is_some_and(|port| port.parse::<u16>().is_ok())
        || local
            .strip_prefix("localhost:")
            .is_some_and(|port| port.parse::<u16>().is_ok())
}

fn write_response(stream: &mut TcpStream, code: u16, reason: &str, body: &str) {
    let body = body.as_bytes();
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn write_json(stream: &mut TcpStream, code: u16, reason: &str, body: &Value) {
    let text = body.to_string();
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        text.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(text.as_bytes());
}

fn handle_message(message: Value, client: &Client) -> (Value, bool) {
    if let Some(batch) = message.as_array() {
        let mut responses = Vec::new();
        for item in batch {
            let (response, has_response) = handle_single(item.clone(), client);
            if has_response {
                responses.push(response);
            }
        }
        if responses.is_empty() {
            return (Value::Null, false);
        }
        return (Value::Array(responses), true);
    }
    handle_single(message, client)
}

fn handle_single(message: Value, client: &Client) -> (Value, bool) {
    let id = message.get("id").cloned();
    let Some(id) = id else {
        return (Value::Null, false);
    };
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(initialize_result(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => call_tool(&params, client),
        "server/discover" => Ok(json!({
            "protocolVersion": "2026-07-28",
            "capabilities": { "tools": {} },
            "serverInfo": server_info(),
        })),
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    let response = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, text)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": text }
        }),
    };
    (response, true)
}

fn server_info() -> Value {
    json!({
        "name": "everyone",
        "version": crate::VERSION,
    })
}

fn initialize_result(params: &Value) -> Value {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("2025-06-18");
    json!({
        "protocolVersion": requested,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": server_info(),
        "instructions": "Call create_config first to find the player and write my-config.json. Use inspect and search_objects for follow-up diagnostics."
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "create_config",
            "description": "One-shot setup: inspect the running game, find the local player and camera, validate search queries, write my-config.json through Rai Pal, and reload it. Call this when asked to set up Everyone or save the player configuration.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "player": { "type": "string", "description": "Optional object path from inspect/search to use instead of auto-detection." },
                    "camera": { "type": "string", "description": "Optional object path from inspect/search to use instead of auto-detection." }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "inspect",
            "description": "Report a compact summary of the running engine, loaded scenes, actual local player, camera, and current Everyone config.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "search_objects",
            "description": "Run the engine's object search. Accepts a full ObjectSearch or a name/tag/component query.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "search": {
                        "type": "object",
                        "description": "Full ObjectSearch with Include and Exclude arrays."
                    },
                    "name": { "type": "string", "description": "Game object name." },
                    "tag": { "type": "string", "description": "Tag or group." },
                    "component": { "type": "string", "description": "Component or node class." },
                    "child_path": { "type": "string", "description": "Child path to resolve from each match." },
                    "include": { "type": "array", "items": { "type": "object" } },
                    "exclude": { "type": "array", "items": { "type": "object" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "write_config",
            "description": "Validate and write my-config.json, then reload the active config.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "config": { "type": "object", "description": "Full Everyone config object." },
                    "json": { "type": "string", "description": "Full Everyone config as JSON text." }
                },
                "additionalProperties": false
            }
        }
    ])
}

fn call_tool(params: &Value, client: &Client) -> std::result::Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "Missing tool name".to_string()))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let result = match name {
        "create_config" => create_config(client, &arguments),
        "inspect" => inspect(client),
        "search_objects" => search_objects(client, &arguments),
        "write_config" => write_config(client, &arguments),
        _ => Err(anyhow!("Unknown tool: {name}")),
    };

    match result {
        Ok(value) => Ok(json!({
            "content": [{ "type": "text", "text": pretty(&value) }],
            "structuredContent": value,
            "isError": false
        })),
        Err(error) => Ok(json!({
            "content": [{ "type": "text", "text": format!("{error:#}") }],
            "isError": true
        })),
    }
}

fn inspect(client: &Client) -> Result<Value> {
    let settings = crate::settings::get();
    let mut result = match request_engine(client, KIND_INSPECT, None) {
        Ok(text) => serde_json::from_str::<Value>(&text).unwrap_or_else(|_| json!({ "raw": text })),
        Err(error) => json!({ "error": format!("{error:#}") }),
    };

    if !result.is_object() {
        result = json!({ "engine_result": result });
    }
    if let Some(object) = result.as_object_mut() {
        object.insert(
            "game".to_string(),
            json!({
                "name": client.config.game_name,
                "client_version": crate::VERSION,
            }),
        );
        object.insert("config".to_string(), serde_json::to_value(&settings)?);
        object.insert(
            "selected_config_id".to_string(),
            serde_json::to_value(crate::settings::selected_config_id())?,
        );
    }
    Ok(result)
}

fn search_objects(client: &Client, arguments: &Value) -> Result<Value> {
    let search = search_from_arguments(arguments)?;
    let text = request_engine(client, KIND_SEARCH_OBJECTS, Some(search))?;
    serde_json::from_str::<Value>(&text)
        .map_err(|error| anyhow!("engine returned invalid JSON: {error}"))
}

fn write_config(client: &Client, arguments: &Value) -> Result<Value> {
    let text = if let Some(json) = arguments.get("json").and_then(Value::as_str) {
        json.to_string()
    } else {
        let config = arguments
            .get("config")
            .or_else(|| arguments.get("settings"))
            .cloned();
        if config.is_none() && arguments.as_object().is_none_or(|object| object.is_empty()) {
            bail!("write_config needs a config object or json string");
        }
        serde_json::to_string_pretty(&config.unwrap_or_else(|| arguments.clone()))?
    };

    let settings = client.write_my_config_json(&text)?;
    let applied = match client.use_config(crate::settings::MY_CONFIG_ID) {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": format!("{error:#}") }),
    };
    Ok(json!({
        "written": true,
        "config": settings,
        "selected_config_id": crate::settings::selected_config_id(),
        "applied": applied,
    }))
}

fn create_config(client: &Client, arguments: &Value) -> Result<Value> {
    let inspection = inspect(client)?;
    let player = select_object(&inspection, "player", arguments.get("player"))?;
    let camera = select_object(&inspection, "camera", arguments.get("camera")).ok();

    let player_path = player
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("The engine did not report a player object path"))?;
    let player_query = choose_query(client, player, player_path)?;
    let camera_query = match &camera {
        Some(camera) => camera
            .get("path")
            .and_then(Value::as_str)
            .and_then(|path| choose_query(client, camera, path).ok()),
        None => None,
    };

    let mut config = inspection
        .get("config")
        .cloned()
        .ok_or_else(|| anyhow!("The current config is unavailable"))?;
    if !config.is_object() {
        config = json!({});
    }
    if let Some(object) = config.as_object_mut() {
        object.insert(
            "LocalPlayer".to_string(),
            json!({ "Include": [query_value(&player_query)], "Exclude": [] }),
        );
        if let Some(camera_query) = &camera_query {
            object.insert(
                "MainCamera".to_string(),
                json!({ "Include": [query_value(camera_query)], "Exclude": [] }),
            );
        }
    }

    let written = write_config(client, &json!({ "config": config }))?;
    Ok(json!({
        "created": true,
        "player_path": player_path,
        "player": player,
        "player_query": query_value(&player_query),
        "camera_path": camera.as_ref().and_then(|value| value.get("path")).cloned(),
        "camera": camera,
        "camera_query": camera_query.as_ref().map(query_value),
        "written": written,
    }))
}

fn select_object<'a>(
    inspection: &'a Value,
    key: &str,
    requested: Option<&Value>,
) -> Result<&'a Value> {
    if let Some(requested) = requested
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        if let Some(object) = inspection.get(key)
            && object.get("path").and_then(Value::as_str) == Some(requested)
        {
            return Ok(object);
        }
        bail!("The requested {key} path {requested} was not the one reported by inspect");
    }

    inspection
        .get(key)
        .filter(|value| !value.is_null())
        .ok_or_else(|| anyhow!("No {key} object was found. Open a save/gameplay scene and retry."))
}

fn choose_query(client: &Client, object: &Value, target_path: &str) -> Result<SearchQuery> {
    let candidates = query_candidates(object);
    if candidates.is_empty() {
        bail!("Could not derive a search query for {target_path}");
    }

    let mut tried = Vec::new();
    for query in candidates {
        let search = ObjectSearch {
            include: vec![query.clone()],
            exclude: Vec::new(),
        };
        let text = request_engine(client, KIND_SEARCH_OBJECTS, Some(search))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| anyhow!("engine returned invalid search JSON: {error}"))?;
        let first_path = value
            .get("matches")
            .and_then(Value::as_array)
            .and_then(|matches| matches.first())
            .and_then(|matched| matched.get("path"))
            .and_then(Value::as_str);

        if first_path == Some(target_path) {
            return Ok(query);
        }
        tried.push(json!({
            "query": query_value(&query),
            "first_path": first_path,
        }));
    }

    bail!(
        "Could not build a search query that resolves to {target_path}. Candidates tried: {}",
        serde_json::to_string(&tried).unwrap_or_default()
    )
}

fn query_candidates(object: &Value) -> Vec<SearchQuery> {
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let tag = object
        .get("tag")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && *value != "Untagged")
        .map(ToString::to_string)
        .or_else(|| {
            object
                .get("groups")
                .and_then(Value::as_array)
                .and_then(|groups| groups.first())
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .unwrap_or_default();
    let components = object
        .get("components")
        .and_then(Value::as_array)
        .map(|components| {
            components
                .iter()
                .filter_map(Value::as_str)
                .filter(|component| !ignored_component(component))
                .take(6)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut candidates = Vec::new();
    push_candidate(&mut candidates, &tag, "", "");
    push_candidate(&mut candidates, &tag, "", &name);
    push_candidate(&mut candidates, "", "", &name);
    for component in &components {
        push_candidate(&mut candidates, &tag, component, &name);
        push_candidate(&mut candidates, &tag, component, "");
        push_candidate(&mut candidates, "", component, &name);
        push_candidate(&mut candidates, "", component, "");
    }

    if let Some(path) = object.get("path").and_then(Value::as_str) {
        let parts = path
            .split('/')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        if parts.len() >= 2 {
            for index in (0..parts.len() - 1).rev() {
                let child_path = parts[index + 1..].join("/");
                if child_path.is_empty() {
                    continue;
                }
                candidates.push(SearchQuery {
                    component: String::new(),
                    tag: String::new(),
                    object_name: parts[index].to_string(),
                    child_path,
                });
            }
        }
    }

    let mut unique = Vec::new();
    for candidate in candidates {
        if candidate.component.is_empty()
            && candidate.tag.is_empty()
            && candidate.object_name.is_empty()
        {
            continue;
        }
        if !unique.iter().any(|value: &SearchQuery| {
            value.component == candidate.component
                && value.tag == candidate.tag
                && value.object_name == candidate.object_name
                && value.child_path == candidate.child_path
        }) {
            unique.push(candidate);
        }
    }
    unique
}

fn push_candidate(
    candidates: &mut Vec<SearchQuery>,
    tag: &str,
    component: &str,
    object_name: &str,
) {
    candidates.push(SearchQuery {
        component: component.to_string(),
        tag: tag.to_string(),
        object_name: object_name.to_string(),
        child_path: String::new(),
    });
}

fn ignored_component(component: &str) -> bool {
    if component.starts_with("EveryoneClient") {
        return true;
    }
    let name = component.rsplit('.').next().unwrap_or(component);
    matches!(
        name,
        "Transform"
            | "RectTransform"
            | "Component"
            | "Object"
            | "Node"
            | "Node2D"
            | "Node3D"
            | "CanvasItem"
            | "Control"
            | "Actor"
    )
}

fn query_value(query: &SearchQuery) -> Value {
    json!({
        "Component": query.component,
        "Tag": query.tag,
        "ObjectName": query.object_name,
        "ChildPath": query.child_path,
    })
}

fn search_from_arguments(arguments: &Value) -> Result<ObjectSearch> {
    if let Some(search) = arguments.get("search") {
        if let Some(text) = search.as_str() {
            return serde_json::from_str(text).map_err(|error| anyhow!("invalid search: {error}"));
        }
        return parse_search(search);
    }

    let mut search = ObjectSearch {
        include: parse_queries(arguments.get("include"))?,
        exclude: parse_queries(arguments.get("exclude"))?,
    };
    let query = parse_query(arguments);
    if !query.component.is_empty()
        || !query.tag.is_empty()
        || !query.object_name.is_empty()
        || !query.child_path.is_empty()
    {
        search.include.push(query);
    }
    if search.include.is_empty() {
        bail!("search_objects needs a search, name, tag, component, or include query");
    }
    Ok(search)
}

fn parse_search(value: &Value) -> Result<ObjectSearch> {
    Ok(ObjectSearch {
        include: parse_queries(value.get("Include").or_else(|| value.get("include")))?,
        exclude: parse_queries(value.get("Exclude").or_else(|| value.get("exclude")))?,
    })
}

fn parse_queries(value: Option<&Value>) -> Result<Vec<SearchQuery>> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(array) = value.as_array() else {
        return Ok(Vec::new());
    };
    Ok(array.iter().map(parse_query).collect())
}

fn parse_query(value: &Value) -> SearchQuery {
    SearchQuery {
        component: text_field(value, &["Component", "component", "class", "type"]),
        tag: text_field(value, &["Tag", "tag", "group"]),
        object_name: text_field(value, &["ObjectName", "object_name", "name", "objectName"]),
        child_path: text_field(value, &["ChildPath", "child_path", "childPath", "path"]),
    }
}

fn text_field(value: &Value, names: &[&str]) -> String {
    for name in names {
        if let Some(text) = value.get(*name).and_then(Value::as_str) {
            return text.to_string();
        }
    }
    String::new()
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn request_engine(client: &Client, kind: i32, search: Option<ObjectSearch>) -> Result<String> {
    let registry = registry();
    let id = registry.next_id.fetch_add(1, Ordering::Relaxed);
    let pending = Arc::new(Pending {
        kind,
        search,
        response: Mutex::new(None),
        ready: Condvar::new(),
    });
    registry
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(id, Arc::clone(&pending));

    client.events.push(Event::inspection(kind, id));

    let deadline = Instant::now() + ENGINE_TIMEOUT;
    let mut response = pending
        .response
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    while response.is_none() {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let (guard, _) = pending
            .ready
            .wait_timeout(response, deadline - now)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        response = guard;
    }

    registry
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&id);

    match response.take() {
        Some(Ok(text)) => Ok(text),
        Some(Err(error)) => Err(anyhow!(error)),
        None => Err(anyhow!(
            "engine did not answer the inspection request; make sure the game is running and the mod is updating"
        )),
    }
}

pub fn submit_result(id: i32, text: &str) {
    let pending = registry()
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned();
    let Some(pending) = pending else {
        return;
    };
    *pending
        .response
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Ok(text.to_string()));
    pending.ready.notify_all();
}

pub fn query_count(id: i32, include: i32) -> i32 {
    let pending = registry()
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned();
    let Some(pending) = pending else {
        return 0;
    };
    if pending.kind != KIND_SEARCH_OBJECTS {
        return 0;
    }
    let Some(search) = pending.search.as_ref() else {
        return 0;
    };
    let queries = if include != 0 {
        &search.include
    } else {
        &search.exclude
    };
    queries.len() as i32
}

pub fn query(id: i32, include: i32, index: i32) -> Option<SearchQuery> {
    let pending = registry()
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned();
    let pending = pending?;
    if pending.kind != KIND_SEARCH_OBJECTS {
        return None;
    }
    let search = pending.search.as_ref()?;
    let queries = if include != 0 {
        &search.include
    } else {
        &search.exclude
    };
    queries.get(index.max(0) as usize).cloned()
}

pub fn status() -> Status {
    status_lock().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_local_hosts() {
        assert!(host_allowed(Some(&"127.0.0.1:43961".to_string()), 43961));
        assert!(host_allowed(Some(&"localhost:43961".to_string()), 43961));
        assert!(!host_allowed(Some(&"127.0.0.1:1".to_string()), 43961));
        assert!(!host_allowed(Some(&"example.com:43961".to_string()), 43961));
    }

    #[test]
    fn builds_search_from_loose_arguments() {
        let search = search_from_arguments(&json!({
            "component": "Camera",
            "child_path": "Head"
        }))
        .unwrap();
        assert_eq!(search.include.len(), 1);
        assert_eq!(search.include[0].component, "Camera");
        assert_eq!(search.include[0].child_path, "Head");

        let search = search_from_arguments(&json!({
            "search": {
                "include": [{ "tag": "Player" }],
                "exclude": [{ "component": "Disabled" }]
            }
        }))
        .unwrap();
        assert_eq!(search.include[0].tag, "Player");
        assert_eq!(search.exclude[0].component, "Disabled");
    }

    #[test]
    fn prefers_tag_and_path_candidates_for_auto_config() {
        let object = json!({
            "name": "Camera",
            "path": "Logic/CameraSystem/CameraRig/Camera",
            "tag": "MainCamera",
            "components": [
                "UnityEngine.Transform",
                "UnityEngine.Camera",
                "EveryoneClient.Players.LocalPlayer"
            ]
        });
        let candidates = query_candidates(&object);
        assert_eq!(candidates[0].tag, "MainCamera");
        assert!(
            candidates
                .iter()
                .any(|query| { query.object_name == "CameraRig" && query.child_path == "Camera" })
        );
        assert!(
            !candidates
                .iter()
                .any(|query| { query.component.contains("EveryoneClient") })
        );
    }
}
