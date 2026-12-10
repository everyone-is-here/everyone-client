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
use crate::events::{Event, KIND_INSPECT, KIND_LIST_OBJECTS, KIND_SEARCH_OBJECTS};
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
        "instructions": "Call find_player for guided third-person player discovery, or find_camera when the default camera is wrong. These workflows return scene info and instructions only; the agent must use inspect, list_objects, and search_objects to reason about the game, then call write_config to update only the relevant section. Choose a parent object with a component or validated tag first, then add ChildPath down to a stable bone or visual child; use object name only as a last resort because name lookup is slowest and most fragile. Objects and components created by the Everyone mod are always filtered out; never use them as player or camera signals."
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "find_player",
            "description": "Start guided player discovery for a third-person game. Returns the current scene overview and step-by-step instructions for using inspect, list_objects, search_objects, and write_config. This tool does not search for the player and does not modify the config.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "find_camera",
            "description": "Start guided camera discovery. Returns the current scene overview and step-by-step instructions for using inspect, list_objects, search_objects, and write_config to replace a wrong default camera. This tool does not search for the camera and does not modify the config.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "inspect",
            "description": "Report a compact summary of the running engine, loaded scenes, runtime fallback player, camera, and current Everyone config. The runtime player is often the camera fallback. Use find_player or find_camera for guided discovery. Everyone-created objects and components are filtered out.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_objects",
            "description": "Paginated full object inventory with real component type names, hierarchy paths, tags, active state, and transforms. Use offset and limit to page through everything. Prefer component or tag searches when you know what you need; use this to discover those names. Everyone-created objects and components are filtered out.",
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
            "name": "search_objects",
            "description": "Run the engine's object search. Pick the parent with a component or a tag proven unique first; object name is a last resort because name lookup is slow and fragile. ChildPath is always applied on top of the matched parent and is usually beneficial for selecting a head/neck/visual child. Objects and components created by the Everyone mod are always filtered out.",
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
        "find_player" => find_player(client, &arguments),
        "find_camera" => find_camera(client, &arguments),
        "inspect" => inspect(client),
        "list_objects" => list_objects(client, &arguments),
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
    let text = request_engine_page(client, KIND_LIST_OBJECTS, None, offset, limit)?;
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
    let text = request_engine_page(client, KIND_SEARCH_OBJECTS, Some(search), 0, limit)?;
    let mut value: Value = serde_json::from_str(&text)
        .map_err(|error| anyhow!("engine returned invalid JSON: {error}"))?;
    sanitize_value(&mut value);
    Ok(value)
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

    validate_config_text(&text)?;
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

fn find_player(client: &Client, _arguments: &Value) -> Result<Value> {
    Ok(json!({
        "workflow": "find_player",
        "writes_config": false,
        "objective": "Discover the real third-person player object and, if reasonable, a stable bone ChildPath. Then call write_config and change only LocalPlayer.",
        "inspect": inspect_raw(client)?,
        "instructions": [
            "The runtime_player in inspect is the mod's current fallback and is often the camera. Do not assume it is the real player.",
            "Start with inspect, then use list_objects with offset/limit to explore every object, including inactive objects and real component type names.",
            "Choose the player parent using a game component or a validated unique tag first. Object name is the slowest and most fragile option and should be last.",
            "ChildPath is additional to the parent query: it is resolved from the parent match. Use it to descend to a stable visual child or bone.",
            "A bone is usually a better LocalPlayer anchor than the player root. Prefer a neck bone, then head, spine, chest, hips, or pelvis. Actual head bones are often too high; Neck is usually a better first attempt.",
            "Search candidate bone names under the player path, or page through list_objects and filter paths with the player path prefix.",
            "Validate the proposed query with search_objects. The first returned match path must be the intended parent or bone path.",
            "Call write_config with the current config, changing only LocalPlayer.Include. Leave MainCamera and other fields untouched.",
            "Report the chosen parent component/tag/name, the ChildPath and bone, why it was chosen, and any remaining uncertainty.",
            "If the user later says the head is too high, too low, or facing the wrong way, change the ChildPath to a different bone before trying position offsets."
        ],
        "search_priority": [
            "component",
            "validated tag",
            "child_path on top of the parent match",
            "object name (last resort)"
        ],
        "next_tools": ["inspect", "list_objects", "search_objects", "write_config"]
    }))
}

fn find_camera(client: &Client, _arguments: &Value) -> Result<Value> {
    Ok(json!({
        "workflow": "find_camera",
        "writes_config": false,
        "objective": "Discover a camera that should replace the current default MainCamera. Then call write_config and change only MainCamera.",
        "inspect": inspect_raw(client)?,
        "instructions": [
            "The camera in inspect is the mod's current default. This workflow is only used when that camera is known to be wrong.",
            "Use inspect for scene overview, then list_objects with offset/limit to find camera objects and their real component type names.",
            "Prefer a game Camera component or a tag proven unique enough. Object name is the slowest and most fragile option and should be last.",
            "Reject debug, flying, preview, photo mode, reflection, minimap, UI, and other non-gameplay cameras unless the user explicitly wants one.",
            "Compensate for inactive objects, additional cameras, and scene-specific cameras by checking active state, scene, and hierarchy.",
            "ChildPath is additional to the parent camera query when a visual/camera child must be selected.",
            "Validate the proposed query with search_objects. The first returned match path must be the intended camera path.",
            "Call write_config with the current config, changing only MainCamera.Include. Leave LocalPlayer and other fields untouched.",
            "Report the chosen camera object, query, and why it is better than the current default."
        ],
        "search_priority": [
            "component",
            "validated tag",
            "child_path on top of the parent match",
            "object name (last resort)"
        ],
        "next_tools": ["inspect", "list_objects", "search_objects", "write_config"]
    }))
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

fn request_engine(client: &Client, kind: i32, search: Option<ObjectSearch>) -> Result<String> {
    request_engine_page(client, kind, search, 0, 0)
}

fn request_engine_page(
    client: &Client,
    kind: i32,
    search: Option<ObjectSearch>,
    offset: i32,
    limit: i32,
) -> Result<String> {
    let registry = registry();
    let id = registry.next_id.fetch_add(1, Ordering::Relaxed);
    let pending = Arc::new(Pending {
        kind,
        search,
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

pub fn page_offset(id: i32) -> i32 {
    pending_by_id(id).map_or(0, |pending| pending.offset)
}

pub fn page_limit(id: i32) -> i32 {
    pending_by_id(id).map_or(0, |pending| pending.limit)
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
    }
}
