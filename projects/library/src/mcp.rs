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
use crate::events::{Event, KIND_INSPECT, KIND_LIST_CHILDREN, KIND_LIST_OBJECTS, KIND_SEARCH_OBJECTS};
use crate::settings::{ObjectSearch, SearchQuery};

const DEFAULT_PORT: u16 = 43961;
const ENGINE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const CONFIG_SCHEMA: &str = include_str!("../schema/everyone-config-schema.json");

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

#[derive(Clone, Default)]
struct EngineRequest {
    search: Option<ObjectSearch>,
    path: Option<String>,
    name_contains: Option<String>,
    depth: i32,
}

struct Pending {
    kind: i32,
    request: EngineRequest,
    offset: i32,
    limit: i32,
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
    let _ = CLIENT.set(client);
    {
        let mut status = status_lock();
        status.enabled = false;
        status.port = DEFAULT_PORT;
    }
    refresh_overlay();
}

pub fn set_enabled(enabled: bool) {
    let port = status_lock().port;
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
    let instructions = [
        "You are fixing an Everyone mod config for the running game. Users usually ask because the default preset is wrong for a third-person game: the mod is falling back to the camera and remote players appear in the wrong place. Unless the user says the game is first person, assume third person.",
        "Always edit the config with write_config. Never edit my-config.json or any file yourself. write_config validates, writes my-config.json immediately, activates it, and returns the applied result.",
        "Start with find_player. It runs the Player-tag probe and returns the scene, config, and all matching candidates so you can decide which one is the real player. Then use list_children on that path and decide whether the player root, a bone, or another visual child is the best LocalPlayer anchor.",
        "If the Player tag does not help, explore with list_children (descendants of a known object) and search_objects (components first, then tags, then names). Use inspect only for scene/camera context and the current config.",
        "A parent query should be a game component or a proven tag. Add ChildPath to descend to a chosen visual child or bone. Object name is the slowest and most fragile signal and should be a last resort.",
        "Call get_config_schema before constructing a config if you need field names or accepted values. Use write_config's patch argument to change only the relevant section; use dry_run to preview validation and a diff without writing.",
        "Objects and components created by the Everyone mod are always filtered out. Never use them as player or camera signals.",
    ]
    .join("\n\n");
    json!({
        "protocolVersion": requested,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": server_info(),
        "instructions": instructions
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "find_player",
            "description": "Start here when asked to fix player detection. Assumes third-person unless the user says otherwise. Runs the Player-tag probe and returns the scene/camera summary, current config, and all Player-tag candidates with their paths, active state, components, and transforms. It does not choose a candidate or a ChildPath and does not write the config. Use list_children on a candidate path to inspect descendants, decide the best anchor yourself, validate with search_objects, then call write_config.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "find_camera",
            "description": "Use when the default camera is known to be wrong or the game is first person and the camera is the player. Returns the scene/camera summary, current config, and instructions for using inspect, list_children, search_objects, and write_config to replace MainCamera. Does not modify the config.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "inspect",
            "description": "Compact summary of the engine, loaded scenes (root names are capped), DontDestroyOnLoad roots, runtime fallback player, camera, current config, and selected config id. The runtime player is often just the camera and is not evidence of the real player. Use find_player for player work. Everyone-created objects and components are filtered out.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_objects",
            "description": "Paginated full object inventory with real component type names, hierarchy paths, tags, active state, and transforms. This is slow for big scenes; prefer search_objects to find a parent, then list_children to inspect its descendants. Everyone-created objects and components are filtered out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "list_children",
            "description": "List descendants of one known object path, without paging through the whole scene. Use this after finding the player/camera parent to discover bones and visual children. Returns each child's relative hierarchy, path, tag, active state, components, and transform, plus total/next_offset for pagination. The parent can be a full path from inspect/search_objects or a unique trailing path such as 'Player (Baby)'. Set depth to 1 for immediate children, or omit it for all descendants. Use name_contains to filter, for example 'neck' or 'head'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Parent object path. Full path or unique trailing path." },
                    "name_contains": { "type": "string", "description": "Case-insensitive substring filter on child names." },
                    "depth": { "type": "integer", "minimum": 0, "maximum": 64, "description": "0 or omitted means all descendants. 1 means immediate children only." },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "required": ["path"],
                "additionalProperties": false
            }
        },
        {
            "name": "search_objects",
            "description": "Run the engine's object search. Start with the Player tag probe when looking for a player; otherwise prefer a component, then a proven tag, and use object name only as a last resort. ChildPath is applied on top of each matched parent and is the normal way to select a head/neck/visual child. Each match reports child_path_resolved/child_path_missing; the response also has a top-level total and explicit warnings when a ChildPath missed. Objects and components created by the Everyone mod are always filtered out.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "search": {
                        "type": "object",
                        "description": "Full ObjectSearch with Include and Exclude arrays."
                    },
                    "name": { "type": "string", "description": "Game object name." },
                    "tag": { "type": "string", "description": "Tag or group." },
                    "component": { "type": "string", "description": "Component or node class. Also accepts reserved values '<Player>' and '<MainCamera>'." },
                    "child_path": { "type": "string", "description": "Child path to resolve from each match." },
                    "include": { "type": "array", "items": { "type": "object" } },
                    "exclude": { "type": "array", "items": { "type": "object" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "get_config_schema",
            "description": "Return the authoritative Everyone config JSON schema plus a short field guide. Call this before constructing or patching a config if you need exact PascalCase field names, allowed values, or the meaning of Include/Exclude/Component/Tag/ObjectName/ChildPath.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "write_config",
            "description": "Validate and write my-config.json, then activate and reload it. There is no separate save step. Use patch to change only the relevant section, for example { 'LocalPlayer': { 'Include': [{ 'Tag': 'Player', 'ChildPath': '...' }] } }; patch is deep-merged onto the current config. config/json are also merged unless replace is true. dry_run validates and returns the diff without writing. The response includes the final config, a field-level diff, and whether it was applied.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "patch": { "type": "object", "description": "Partial config deep-merged onto the current config." },
                    "config": { "type": "object", "description": "Full or partial config object, merged onto the current config unless replace is true." },
                    "json": { "type": "string", "description": "Config as JSON text, merged onto the current config unless replace is true." },
                    "replace": { "type": "boolean", "description": "Replace the whole config instead of merging. Default false." },
                    "dry_run": { "type": "boolean", "description": "Validate and return the diff without writing. Default false." }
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
        "find_player" => find_player(client, &arguments),
        "find_camera" => find_camera(client, &arguments),
        "inspect" => inspect(client),
        "list_objects" => list_objects(client, &arguments),
        "list_children" => list_children(client, &arguments),
        "search_objects" => search_objects(client, &arguments),
        "get_config_schema" => config_schema(),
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

fn list_objects(client: &Client, arguments: &Value) -> Result<Value> {
    let offset = arguments
        .get("offset")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, i64::from(i32::MAX)) as i32;
    let limit = arguments
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(200)
        .clamp(1, 500) as i32;
    let text = request_engine_page(client, KIND_LIST_OBJECTS, EngineRequest::default(), offset, limit)?;
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|error| anyhow!("engine returned invalid JSON: {error}"))?;
    sanitize_value(&mut value);
    if let Some(next) = value.get("next_offset").and_then(Value::as_i64)
        && next <= i64::from(offset)
    {
        bail!("engine returned a non-advancing next_offset ({next}) for offset {offset}");
    }
    Ok(value)
}

fn inspect(client: &Client) -> Result<Value> {
    let mut result = inspect_raw(client)?;
    if let Some(object) = result.as_object_mut() {
        object.insert(
            "search_priority".to_string(),
            json!([
                "component",
                "tag (when validated as unique enough)",
                "child_path on top of the parent match for a stable head/neck/visual child",
                "object name (last resort, slow and fragile)"
            ]),
        );
    }
    Ok(result)
}

fn inspect_raw(client: &Client) -> Result<Value> {
    let settings = crate::settings::get();
    let mut result = match request_engine(client, KIND_INSPECT, EngineRequest::default()) {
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
        let runtime_player = object.remove("player").unwrap_or(Value::Null);
        object.insert("runtime_player".to_string(), runtime_player);
    }
    sanitize_value(&mut result);
    Ok(result)
}

fn search_objects(client: &Client, arguments: &Value) -> Result<Value> {
    let search = search_from_arguments(arguments)?;
    validate_search_queries(&search)?;
    let limit = arguments
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(200)
        .clamp(1, 500) as i32;
    search_value(client, search, limit)
}

fn search_value(client: &Client, search: ObjectSearch, limit: i32) -> Result<Value> {
    let request = EngineRequest {
        search: Some(search),
        ..EngineRequest::default()
    };
    let text = request_engine_page(client, KIND_SEARCH_OBJECTS, request, 0, limit)?;
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|error| anyhow!("engine returned invalid JSON: {error}"))?;
    sanitize_value(&mut value);
    Ok(value)
}

fn list_children(client: &Client, arguments: &Value) -> Result<Value> {
    let path = arguments
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if path.is_empty() {
        bail!("list_children needs a path, such as the selected_candidate_path from find_player or a path from search_objects");
    }
    let name_contains = arguments
        .get("name_contains")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let depth = arguments
        .get("depth")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 64) as i32;
    let offset = arguments
        .get("offset")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, i64::from(i32::MAX)) as i32;
    let limit = arguments
        .get("limit")
        .and_then(Value::as_i64)
        .unwrap_or(200)
        .clamp(1, 500) as i32;

    let value = children_value(client, path, &name_contains, depth, offset, limit)?;
    if let Some(next) = value.get("next_offset").and_then(Value::as_i64)
        && next <= i64::from(offset)
    {
        bail!("engine returned a non-advancing next_offset ({next}) for offset {offset}");
    }
    Ok(value)
}

fn children_value(
    client: &Client,
    path: &str,
    name_contains: &str,
    depth: i32,
    offset: i32,
    limit: i32,
) -> Result<Value> {
    let request = EngineRequest {
        path: Some(path.to_string()),
        name_contains: (!name_contains.is_empty()).then(|| name_contains.to_string()),
        depth,
        ..EngineRequest::default()
    };
    let text = request_engine_page(client, KIND_LIST_CHILDREN, request, offset, limit)?;
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|error| anyhow!("engine returned invalid JSON: {error}"))?;
    sanitize_value(&mut value);
    Ok(value)
}

fn config_schema() -> Result<Value> {
    let schema: Value = serde_json::from_str(CONFIG_SCHEMA)?;
    Ok(json!({
        "schema": schema,
        "field_guide": {
            "LocalPlayer": "ObjectSearch that decides where remote player models are anchored.",
            "MainCamera": "ObjectSearch that decides which camera is used for facing and near hiding.",
            "Origin": "Optional ObjectSearch for floating-origin or room-relative games. Most games do not need it.",
            "ObjectSearch": {
                "Include": "Ordered list of SearchQuery. The first query that finds an object wins.",
                "Exclude": "Any matching query removes an object from the Include results."
            },
            "SearchQuery": {
                "Component": "Full or short component type name. Most robust. Reserved values: '<Player>' and '<MainCamera>'.",
                "Tag": "Unity tag. 'Player' is the usual cheap first probe.",
                "ObjectName": "Case-insensitive object name. Slowest and most fragile; last resort.",
                "ChildPath": "Path relative to the matched object, for example 'Hips/Spine/Neck'. Used to pick a head/neck/visual child."
            }
        },
        "notes": [
            "Config keys are PascalCase, including Include, Exclude, Component, Tag, ObjectName, and ChildPath.",
            "Include order matters: the first query that finds an object wins.",
            "LocalPlayer and MainCamera are ObjectSearch objects; ChildPath belongs inside each SearchQuery.",
            "Use write_config with a patch to change only one section. write_config writes immediately and activates the config."
        ]
    }))
}

fn write_config(client: &Client, arguments: &Value) -> Result<Value> {
    let dry_run = arguments
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let replace = arguments
        .get("replace")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let candidate = if let Some(patch) = arguments.get("patch") {
        patch.clone()
    } else if let Some(json) = arguments.get("json").and_then(Value::as_str) {
        serde_json::from_str(json).map_err(|error| anyhow!("invalid config JSON: {error}"))?
    } else if let Some(config) = arguments
        .get("config")
        .or_else(|| arguments.get("settings"))
    {
        config.clone()
    } else {
        let mut config = arguments.clone();
        if let Some(object) = config.as_object_mut() {
            object.remove("dry_run");
            object.remove("replace");
        }
        if config.as_object().is_none_or(|object| object.is_empty()) {
            bail!("write_config needs a patch, config object, or json string");
        }
        config
    };

    if !candidate.is_object() {
        bail!("write_config config must be a JSON object");
    }

    let current = serde_json::to_value(crate::settings::get())?;
    let next = if replace {
        candidate
    } else {
        let mut merged = current.clone();
        merge_patch(&mut merged, &candidate);
        merged
    };
    let text = serde_json::to_string_pretty(&next)?;
    validate_config_text(&text)?;
    let changes = diff_values(&current, &next);

    if dry_run {
        return Ok(json!({
            "written": false,
            "dry_run": true,
            "valid": true,
            "changes": changes,
            "config": next,
            "selected_config_id": crate::settings::selected_config_id(),
            "note": "No file was written. Call write_config again without dry_run to apply."
        }));
    }

    let settings = client.write_my_config_json(&text)?;
    let applied = match client.use_config(crate::settings::MY_CONFIG_ID) {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": format!("{error:#}") }),
    };
    Ok(json!({
        "written": true,
        "dry_run": false,
        "wrote_immediately": true,
        "config": settings,
        "changes": changes,
        "selected_config_id": crate::settings::selected_config_id(),
        "applied": applied,
        "note": "my-config.json was written and activated immediately. There was no separate save step."
    }))
}

fn merge_patch(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                if value.is_null() {
                    target.remove(key);
                } else {
                    merge_patch(target.entry(key.clone()).or_insert(Value::Null), value);
                }
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

fn diff_values(before: &Value, after: &Value) -> Vec<Value> {
    let mut changes = Vec::new();
    collect_diff("", before, after, &mut changes);
    changes.truncate(200);
    changes
}

fn collect_diff(path: &str, before: &Value, after: &Value, changes: &mut Vec<Value>) {
    if before == after {
        return;
    }
    match (before, after) {
        (Value::Object(before), Value::Object(after)) => {
            let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match (before.get(key), after.get(key)) {
                    (Some(left), Some(right)) => collect_diff(&child_path, left, right, changes),
                    (Some(left), None) => changes.push(json!({
                        "path": child_path,
                        "before": left,
                        "after": Value::Null
                    })),
                    (None, Some(right)) => changes.push(json!({
                        "path": child_path,
                        "before": Value::Null,
                        "after": right
                    })),
                    (None, None) => {}
                }
            }
        }
        _ => changes.push(json!({
            "path": path,
            "before": before,
            "after": after
        })),
    }
}

fn find_player(client: &Client, _arguments: &Value) -> Result<Value> {
    let inspect = inspect_raw(client)?;
    let tag_search = ObjectSearch {
        include: vec![SearchQuery {
            tag: "Player".to_string(),
            ..SearchQuery::default()
        }],
        exclude: Vec::new(),
    };
    let found = search_value(client, tag_search, 100)?;
    let matches = found
        .get("matches")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let total = found
        .get("total")
        .and_then(Value::as_i64)
        .unwrap_or(matches.len() as i64);
    let active_count = matches
        .iter()
        .filter(|candidate| bool_field(candidate, "active_in_hierarchy"))
        .count();
    let inactive_count = matches.len().saturating_sub(active_count);
    let candidates: Vec<Value> = matches.iter().take(50).map(compact_candidate).collect();
    let candidates_truncated = matches.len() > candidates.len();

    Ok(json!({
        "workflow": "find_player",
        "writes_config": false,
        "assumes": "third-person unless the user said first-person",
        "objective": "Find the real third-person player object and decide whether the player root or a child bone/visual object is the best LocalPlayer anchor. Then change only LocalPlayer via write_config.",
        "inspect": inspect,
        "player_tag_results": {
            "total": total,
            "active": active_count,
            "inactive": inactive_count,
            "candidates": candidates,
            "candidates_truncated": candidates_truncated,
            "error": found.get("error")
        },
        "instructions": [
            "The runtime_player in inspect is the mod's current fallback and is often the camera. Do not treat it as the real player.",
            "The Player tag is the cheap first probe. It is not proof: prefabs, menu clones, and inactive copies can share the tag. Judge each candidate by active state, scene, components, and hierarchy.",
            "If one candidate is the actual player, call list_children with its path to inspect descendants. Use name_contains or depth to narrow the result. Decide yourself whether the player root, a neck/head/spine bone, or another visual child is the best anchor for this game.",
            "If the Player tag is missing or none of its candidates look right, search likely player components (CharacterController, Rigidbody, Animator, PlayerInput, PlayerMovement, PlayerController, etc.), then use list_children on plausible scene roots. Page list_objects only if you must scan the whole scene.",
            "Build the final query from a game component or a validated tag, then add ChildPath for the chosen child. ObjectName is the slowest and most fragile signal and should be a last resort.",
            "Validate the final query with search_objects. Confirm the first match is the intended parent and that child_path_resolved is true when ChildPath is used. Watch for multiple candidates and for ChildPath misses.",
            "Write with write_config and a patch. Change only LocalPlayer.Include; leave MainCamera, BaseScale, Rendering, and other fields untouched unless the user asked for them.",
            "write_config writes my-config.json immediately and activates it. There is no separate save step. Use dry_run first if you want a diff without writing.",
            "Report the chosen parent, ChildPath, why it was chosen, and any remaining uncertainty. If the user later says the head is too high or low, try another child before adding offsets.",
            "Call get_config_schema if you need exact field names or allowed values."
        ],
        "search_priority": [
            "Player tag first, as a cheap probe",
            "component (best parent signal when the tag is ambiguous or absent)",
            "child_path on top of the parent match for a chosen child",
            "validated tag",
            "object name (last resort)"
        ],
        "next_tools": ["list_children", "search_objects", "write_config", "get_config_schema"]
    }))
}

fn find_camera(client: &Client, _arguments: &Value) -> Result<Value> {
    Ok(json!({
        "workflow": "find_camera",
        "writes_config": false,
        "objective": "Discover a camera that should replace the current default MainCamera, then change only MainCamera via write_config.",
        "inspect": inspect_raw(client)?,
        "instructions": [
            "The camera in inspect is the mod's current default. Use this workflow only when that camera is known to be wrong or the game is first person.",
            "Use inspect for scene context, then search_objects with component 'Camera' or list_children of a known camera rig. Use list_objects only if you must page the whole scene.",
            "Prefer a game Camera component or a proven tag. Object name is the slowest and most fragile option and should be last.",
            "Reject debug, flying, preview, photo mode, reflection, minimap, UI, and other non-gameplay cameras unless the user explicitly wants one.",
            "Check active state, scene, and hierarchy. Add ChildPath only when a camera rig needs a nested camera/visual child.",
            "Validate the proposed query with search_objects and confirm child_path_resolved is true when you used ChildPath.",
            "Call write_config with a patch containing only MainCamera.Include. Leave LocalPlayer and other fields untouched.",
            "Report the chosen camera object, query, and why it is better than the current default."
        ],
        "search_priority": [
            "component",
            "validated tag",
            "child_path on top of the parent match",
            "object name (last resort)"
        ],
        "next_tools": ["list_children", "search_objects", "write_config", "get_config_schema"]
    }))
}

fn bool_field(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn compact_candidate(candidate: &Value) -> Value {
    json!({
        "name": candidate.get("name"),
        "path": candidate.get("path"),
        "scene": candidate.get("scene"),
        "tag": candidate.get("tag"),
        "active_self": candidate.get("active_self"),
        "active_in_hierarchy": candidate.get("active_in_hierarchy"),
        "components": candidate.get("components"),
        "transform": candidate.get("transform")
    })
}

fn is_everyone_component(component: &str) -> bool {
    component.starts_with("EveryoneClient") || component.starts_with("Everyone.")
}

fn validate_search_queries(search: &ObjectSearch) -> Result<()> {
    for query in search.include.iter().chain(search.exclude.iter()) {
        if is_everyone_component(&query.component) {
            bail!(
                "Everyone-created components are ignored. Use a component from the base game or a validated tag instead."
            );
        }
    }
    Ok(())
}

fn validate_config_text(text: &str) -> Result<()> {
    let value: Value = serde_json::from_str(text)?;
    let Some(object) = value.as_object() else {
        bail!("config must be a JSON object");
    };
    const TOP_LEVEL: &[&str] = &[
        "$schema",
        "BaseScale",
        "LocalPlayer",
        "MainCamera",
        "Origin",
        "RemotePlayer",
        "Note",
        "Rendering",
    ];
    for key in object.keys() {
        if !TOP_LEVEL.contains(&key.as_str()) {
            bail!(
                "unknown top-level config field '{key}'. Allowed fields: {}. Call get_config_schema for exact names.",
                TOP_LEVEL.join(", ")
            );
        }
    }
    for section in ["LocalPlayer", "MainCamera", "Origin"] {
        let Some(search) = object.get(section).and_then(Value::as_object) else {
            continue;
        };
        for key in search.keys() {
            if key != "Include" && key != "Exclude" {
                bail!(
                    "unknown {section} field '{key}'. Only Include and Exclude are allowed; ChildPath belongs inside each SearchQuery."
                );
            }
        }
        for list in ["Include", "Exclude"] {
            let Some(queries) = search.get(list).and_then(Value::as_array) else {
                continue;
            };
            for query in queries {
                let Some(query) = query.as_object() else {
                    bail!("{section}.{list} entries must be JSON objects");
                };
                for key in query.keys() {
                    if !["Component", "Tag", "ObjectName", "ChildPath"].contains(&key.as_str()) {
                        bail!(
                            "unknown SearchQuery field '{key}' in {section}.{list}. Allowed fields: Component, Tag, ObjectName, ChildPath."
                        );
                    }
                }
            }
        }
    }

    let settings: crate::settings::Settings = serde_json::from_str(text)?;
    for (name, search) in [
        ("LocalPlayer", &settings.local_player),
        ("MainCamera", &settings.main_camera),
        ("Origin", &settings.origin),
    ] {
        for query in search.include.iter().chain(search.exclude.iter()) {
            if is_everyone_component(&query.component) {
                bail!(
                    "{name} must not use Everyone-created component {}. Choose a component from the base game or a validated tag.",
                    query.component
                );
            }
        }
    }
    Ok(())
}

fn is_everyone_object(value: &Value) -> bool {
    let name = value.get("name").and_then(Value::as_str).unwrap_or("");
    let path = value.get("path").and_then(Value::as_str).unwrap_or("");
    if matches!(name, "NetworkManager" | "UniverseLibBehaviour")
        || name.starts_with("RemotePlayer$")
        || name.starts_with("EveryoneNote")
        || name.starts_with("EveryoneCollectible")
    {
        return true;
    }
    if [
        "/NetworkManager",
        "/UniverseLibBehaviour",
        "/RemotePlayer$",
        "/PlayerScaleWrapper_",
        "/PlayerModel_",
        "/EveryoneNote",
        "/NoteDot",
        "/EveryoneCollectible",
    ]
    .iter()
    .any(|marker| path.contains(marker))
    {
        return true;
    }

    value
        .get("components")
        .and_then(Value::as_array)
        .is_some_and(|components| {
            components
                .iter()
                .filter_map(Value::as_str)
                .any(|component| {
                    is_everyone_component(component)
                        && !component.starts_with("EveryoneClient.Players.LocalPlayer")
                })
        })
}

fn sanitize_value(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.retain(|item| !is_everyone_object(item));
            for item in items.iter_mut() {
                sanitize_value(item);
            }
        }
        Value::Object(object) => {
            if let Some(components) = object.get_mut("components").and_then(Value::as_array_mut) {
                components.retain(|component| {
                    component
                        .as_str()
                        .is_none_or(|component| !is_everyone_component(component))
                });
            }
            for child in object.values_mut() {
                sanitize_value(child);
            }
        }
        _ => {}
    }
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

fn request_engine(client: &Client, kind: i32, request: EngineRequest) -> Result<String> {
    request_engine_page(client, kind, request, 0, 0)
}

fn request_engine_page(
    client: &Client,
    kind: i32,
    request: EngineRequest,
    offset: i32,
    limit: i32,
) -> Result<String> {
    let registry = registry();
    let id = registry.next_id.fetch_add(1, Ordering::Relaxed);
    let pending = Arc::new(Pending {
        kind,
        request,
        offset,
        limit,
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
    let Some(search) = pending.request.search.as_ref() else {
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
    let search = pending.request.search.as_ref()?;
    let queries = if include != 0 {
        &search.include
    } else {
        &search.exclude
    };
    queries.get(index.max(0) as usize).cloned()
}

pub fn page_offset(id: i32) -> i32 {
    pending_by_id(id).map_or(0, |pending| pending.offset)
}

pub fn page_limit(id: i32) -> i32 {
    pending_by_id(id).map_or(0, |pending| pending.limit)
}

pub fn inspection_filter(id: i32) -> Option<(String, String, i32)> {
    let pending = pending_by_id(id)?;
    if pending.kind != KIND_LIST_CHILDREN {
        return None;
    }
    Some((
        pending.request.path.clone().unwrap_or_default(),
        pending
            .request
            .name_contains
            .clone()
            .unwrap_or_default(),
        pending.request.depth,
    ))
}

fn pending_by_id(id: i32) -> Option<Arc<Pending>> {
    registry()
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .cloned()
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
    fn filters_everyone_objects_and_components() {
        let mut value = json!([
            {
                "name": "Camera",
                "path": "Logic/Camera",
                "components": ["UnityEngine.Camera", "EveryoneClient.Players.LocalPlayer"]
            },
            {
                "name": "Pet",
                "path": "Base/Player/Pet",
                "components": ["EveryoneClient.Players.Pet"]
            },
            {
                "name": "NetworkManager",
                "path": "DontDestroyOnLoad/NetworkManager",
                "components": []
            }
        ]);

        sanitize_value(&mut value);
        let items = value.as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["name"], "Camera");
        assert_eq!(items[0]["components"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn rejects_everyone_components_in_queries_and_configs() {
        let search = ObjectSearch {
            include: vec![SearchQuery {
                component: "EveryoneClient.Players.LocalPlayer".to_string(),
                ..SearchQuery::default()
            }],
            exclude: Vec::new(),
        };
        assert!(validate_search_queries(&search).is_err());

        let text = r#"{
            "LocalPlayer": {
                "Include": [{
                    "Component": "EveryoneClient.Players.LocalPlayer"
                }]
            }
        }"#;
        assert!(validate_config_text(text).is_err());

        let text = r#"{
            "LocalPlayer": {
                "ChildPath": "Head"
            }
        }"#;
        assert!(validate_config_text(text).is_err());
    }

    #[test]
    fn merges_config_patches_and_reports_diffs() {
        let mut base = json!({
            "BaseScale": 1.0,
            "LocalPlayer": { "Include": [], "Exclude": [] },
            "MainCamera": { "Include": [], "Exclude": [] }
        });
        let patch = json!({
            "LocalPlayer": { "Include": [{ "Tag": "Player", "ChildPath": "Neck" }] }
        });
        merge_patch(&mut base, &patch);
        assert_eq!(base["BaseScale"], 1.0);
        assert_eq!(base["MainCamera"]["Include"], json!([]));
        assert_eq!(base["LocalPlayer"]["Include"][0]["ChildPath"], "Neck");

        let after = json!({ "LocalPlayer": { "Include": [{ "Tag": "Player" }] } });
        let changes = diff_values(&base, &after);
        assert!(changes.iter().any(|change| change["path"] == "LocalPlayer.Include"));
    }

}
