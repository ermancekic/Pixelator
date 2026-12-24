//! The MCP server as the editor shows and controls it: whether it runs, its statistics, and the sessions of agents.
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use tokio::sync::{broadcast, watch};

use crate::lock;
use crate::mcp::ClientInfo;
use crate::store::now;

const SESSION_IDLE_MS: i64 = 300_000;
/// The clock value meaning "read the system clock".
const SYSTEM_CLOCK: i64 = i64::MIN;

/// The agents the editor names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Agent {
    Claude,
    Codex,
    Antigravity,
}

impl Agent {
    const ALL: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Antigravity];

    fn key(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Antigravity => "antigravity",
        }
    }

    /// Antigravity comes first, because its name can stand beside that of the model it uses.
    fn of(client: &ClientInfo) -> Option<Agent> {
        let name = client.name.to_lowercase();
        [Agent::Antigravity, Agent::Claude, Agent::Codex]
            .into_iter()
            .find(|agent| name.contains(agent.key()))
    }
}

struct Session {
    agent: Option<Agent>,
    last_seen: i64,
    active_requests: usize,
    /// The server was stopped; the session ends with its last request.
    closing: bool,
    /// Whether the client holds the session's stream for server messages.
    streaming: bool,
    /// Tells that stream to end.
    closed: watch::Sender<bool>,
}

struct State {
    running: bool,
    started_at: Option<String>,
    requests: u64,
    tool_calls: u64,
    active_requests: i64,
    last_request_at: Option<String>,
    last_seen: HashMap<Agent, String>,
    sessions: HashMap<String, Session>,
}

impl State {
    /// Notes that a session's client is there.
    fn touch(&mut self, id: &str, now: i64) {
        if let Some(session) = self.sessions.get_mut(id) {
            session.last_seen = now;
            if let Some(agent) = session.agent {
                self.last_seen.insert(agent, iso(now));
            }
        }
    }

    fn close(&mut self, id: &str) -> bool {
        let session = self.sessions.remove(id);
        session
            .inspect(|session| {
                let _ = session.closed.send(true);
            })
            .is_some()
    }
}

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap_or_default()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

pub struct McpServer {
    port: u16,
    events: broadcast::Sender<String>,
    state: Mutex<State>,
    /// Session time in milliseconds, frozen by set_clock, or SYSTEM_CLOCK.
    clock: AtomicI64,
}

impl McpServer {
    pub fn new(port: u16, events: broadcast::Sender<String>) -> Self {
        McpServer {
            port,
            events,
            state: Mutex::new(State {
                running: true,
                started_at: Some(now()),
                requests: 0,
                tool_calls: 0,
                active_requests: 0,
                last_request_at: None,
                last_seen: HashMap::new(),
                sessions: HashMap::new(),
            }),
            clock: AtomicI64::new(SYSTEM_CLOCK),
        }
    }

    pub fn set_clock(&self, ms: Option<i64>) {
        self.clock
            .store(ms.unwrap_or(SYSTEM_CLOCK), Ordering::Relaxed);
    }

    fn now_ms(&self) -> i64 {
        match self.clock.load(Ordering::Relaxed) {
            SYSTEM_CLOCK => chrono::Utc::now().timestamp_millis(),
            frozen => frozen,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn describe(&self, state: &State) -> Value {
        let agents = Agent::ALL
            .into_iter()
            .map(|agent| {
                let sessions = state
                    .sessions
                    .values()
                    .filter(|session| session.agent == Some(agent) && !session.closing)
                    .count();
                let status = json!({ "connected": sessions > 0, "sessions": sessions, "lastSeenAt": state.last_seen.get(&agent) });
                (agent.key().to_string(), status)
            })
            .collect::<Map<_, _>>();
        json!({
            "running": state.running,
            "endpoint": format!("http://127.0.0.1:{}/mcp", self.port),
            "startedAt": state.started_at,
            "requests": state.requests,
            "toolCalls": state.tool_calls,
            "activeRequests": state.active_requests,
            "lastRequestAt": state.last_request_at,
            "agents": agents,
        })
    }

    pub fn status(&self) -> Value {
        self.describe(&self.state())
    }

    /// The status as an event for editors.
    pub fn status_event(status: Value) -> String {
        format!("data: {}\n\n", json!({ "type": "mcp", "status": status }))
    }

    /// Tells every editor the new status.
    fn announce(&self, state: &State) {
        let _ = self.events.send(Self::status_event(self.describe(state)));
    }

    pub fn is_running(&self) -> bool {
        self.state().running
    }

    /// Starts or stops the server and answers its status. Stopping lets requests end that are being answered.
    pub fn set_running(&self, running: bool) -> Value {
        let mut state = self.state();
        if running != state.running {
            state.running = running;
            state.started_at = running.then(now);
            if !running {
                state.sessions.retain(|_, session| {
                    session.closing = true;
                    let busy = session.active_requests > 0;
                    if !busy {
                        let _ = session.closed.send(true);
                    }
                    busy
                });
            }
            self.announce(&state);
        }
        self.describe(&state)
    }

    /// Ends sessions whose client was silent for five minutes and holds no stream; its next request must initialize again.
    pub fn expire_idle(&self) {
        let now = self.now_ms();
        self.close_where(|session| {
            session.active_requests == 0
                && !session.streaming
                && now - session.last_seen >= SESSION_IDLE_MS
        });
    }

    pub fn close_all(&self) {
        self.close_where(|_| true);
    }

    fn close_where(&self, ends: impl Fn(&Session) -> bool) {
        let mut state = self.state();
        let ids: Vec<String> = state
            .sessions
            .iter()
            .filter(|(_, session)| ends(session))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            state.close(id);
        }
        if !ids.is_empty() {
            self.announce(&state);
        }
    }

    /// Whether a client may go on with a session.
    pub fn has_session(&self, id: &str) -> bool {
        let state = self.state();
        state
            .sessions
            .get(id)
            .is_some_and(|session| !session.closing)
    }

    /// Opens a session for a client and returns its ID. Editors hear of it when the request that opened it ends.
    pub fn open_session(&self, client: &ClientInfo) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let mut state = self.state();
        let session = Session {
            agent: Agent::of(client),
            last_seen: 0,
            active_requests: 0,
            closing: !state.running,
            streaming: false,
            closed: watch::channel(false).0,
        };
        state.sessions.insert(id.clone(), session);
        state.touch(&id, self.now_ms());
        id
    }

    /// Notes a sign of life from a session's client.
    pub fn touch(&self, id: &str) {
        let mut state = self.state();
        state.touch(id, self.now_ms());
        self.announce(&state);
    }

    pub fn close_session(&self, id: &str) {
        let mut state = self.state();
        if state.close(id) {
            self.announce(&state);
        }
    }

    /// Counts a POST as active until the returned guard is dropped, also when the client goes away.
    pub fn begin_request(&self, session: Option<&str>, tool_call: bool) -> ActiveRequest<'_> {
        let mut state = self.state();
        state.requests += 1;
        state.active_requests += 1;
        state.tool_calls += u64::from(tool_call);
        state.last_request_at = Some(now());
        if let Some(id) = session {
            state.touch(id, self.now_ms());
            if let Some(session) = state.sessions.get_mut(id) {
                session.active_requests += 1;
            }
        }
        self.announce(&state);
        ActiveRequest {
            server: self,
            session: session.map(str::to_string),
        }
    }

    fn end_request(&self, session: Option<&str>) {
        let mut state = self.state();
        state.active_requests -= 1;
        if let Some(id) = session
            && let Some(session) = state.sessions.get_mut(id)
        {
            session.active_requests -= 1;
            if session.closing && session.active_requests == 0 {
                state.close(id);
            }
        }
        self.announce(&state);
    }

    /// Reserves a session's stream for server messages and returns what ends it; None while the client holds one.
    pub fn open_stream(&self, id: &str) -> Option<watch::Receiver<bool>> {
        let mut state = self.state();
        let session = state.sessions.get_mut(id)?;
        if session.streaming {
            return None;
        }
        session.streaming = true;
        let closed = session.closed.subscribe();
        self.announce(&state);
        Some(closed)
    }

    pub fn close_stream(&self, id: &str) {
        let mut state = self.state();
        if let Some(session) = state.sessions.get_mut(id) {
            session.streaming = false;
        }
        state.touch(id, self.now_ms());
        self.announce(&state);
    }
}

/// A POST that is being answered.
pub struct ActiveRequest<'a> {
    server: &'a McpServer,
    session: Option<String>,
}

impl Drop for ActiveRequest<'_> {
    fn drop(&mut self) {
        self.server.end_request(self.session.as_deref());
    }
}
