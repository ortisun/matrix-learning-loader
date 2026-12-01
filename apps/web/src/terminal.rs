use crate::Locale;
use leptos::prelude::*;
#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
use std::time::Duration;
use terminal_protocol::{MAX_COLUMNS, MAX_ROWS, MIN_COLUMNS, MIN_ROWS};

#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(10);
#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
const RECONNECT_WINDOW: Duration = Duration::from_secs(60);

#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
fn retry_delay(attempt: u8, jitter_per_mille: u16, retry_after: Option<Duration>) -> Duration {
    let seconds = match attempt {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => 10,
    };
    let jitter = jitter_per_mille.clamp(850, 1_150) as u64;
    let backoff = Duration::from_millis(seconds * jitter);
    backoff
        .min(MAX_RECONNECT_DELAY)
        .max(retry_after.unwrap_or_default())
}

#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
fn retry_fits(elapsed: Duration, delay: Duration) -> bool {
    elapsed
        .checked_add(delay)
        .is_some_and(|next| next < RECONNECT_WINDOW)
}

#[cfg(any(all(feature = "hydrate", target_arch = "wasm32"), test))]
fn retryable_close(code: u16) -> bool {
    matches!(code, 1001 | 1005 | 1006 | 1011 | 1012)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(all(feature = "hydrate", target_arch = "wasm32")),
    allow(dead_code)
)]
enum Phase {
    Disconnected,
    RequestingTicket,
    Reconnecting,
    Connecting,
    Attached,
    Closed,
    Error,
}

impl Phase {
    const fn attribute(self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::RequestingTicket => "requesting-ticket",
            Self::Reconnecting => "reconnecting",
            Self::Connecting => "connecting",
            Self::Attached => "connected",
            Self::Closed => "closed",
            Self::Error => "error",
        }
    }

    const fn busy(self) -> bool {
        matches!(
            self,
            Self::RequestingTicket | Self::Reconnecting | Self::Connecting
        )
    }

    const fn active(self) -> bool {
        self.busy() || matches!(self, Self::Attached)
    }
}

#[component]
pub(super) fn Terminal(locale: Locale, attempt_id: String, csrf: String) -> impl IntoView {
    let phase = RwSignal::new(Phase::Disconnected);
    let output = RwSignal::new(String::new());
    let status = RwSignal::new(locale.text(
        "Disconnected. Connect when you are ready.",
        "Desconectado. Conecte quando estiver pronto.",
    ));
    let columns = RwSignal::new(80_u16);
    let rows = RwSignal::new(24_u16);
    let cursor_row = RwSignal::new(0_u16);
    let cursor_column = RwSignal::new(0_u16);

    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let _ = (&attempt_id, &csrf);

    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let connect = move |_| {};
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let disconnect = move |_| {};
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let resize = move |_| {};
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let keyboard = move |_| {};

    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    let client = browser::Client::new(
        locale,
        attempt_id,
        csrf,
        phase,
        output,
        status,
        columns,
        rows,
        cursor_row,
        cursor_column,
    );
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    let connect = {
        let client = client.clone();
        move |_| client.connect()
    };
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    let disconnect = {
        let client = client.clone();
        move |_| client.disconnect()
    };
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    let resize = {
        let client = client.clone();
        move |_| client.resize()
    };
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    let keyboard = move |event| client.keydown(event);

    view! {
        <section id="lab-terminal" class="lab-terminal" data-terminal-ready="true"
            data-terminal-state=move || phase.get().attribute()>
            <div class="terminal-heading">
                <div>
                    <p class="terminal-eyebrow">{locale.text("Isolated workspace", "Ambiente isolado")}</p>
                    <h2>{locale.text("Laboratory terminal", "Terminal do laboratório")}</h2>
                </div>
                <p class="terminal-status" role="status" aria-live="polite"
                    data-terminal-status>{move || status.get()}</p>
            </div>
            <p class="terminal-guidance">{locale.text(
                "This shell is temporary. Working files remain in the laboratory when this connection ends, but the shell itself may restart.",
                "Este shell é temporário. Os arquivos de trabalho permanecem no laboratório quando a conexão termina, mas o shell pode reiniciar.",
            )}</p>
            <div class="terminal-toolbar">
                <button type="button" data-terminal-connect on:click=connect
                    disabled=move || phase.get().busy() || phase.get() == Phase::Attached>
                    {locale.text("Connect terminal", "Conectar terminal")}
                </button>
                <button type="button" class="terminal-secondary" data-terminal-disconnect
                    on:click=disconnect disabled=move || !phase.get().active()>
                    {locale.text("Disconnect", "Desconectar")}
                </button>
                <div class="terminal-size" data-terminal-resize>
                    <label>{locale.text("Columns", "Colunas")}
                        <input type="number" min=MIN_COLUMNS max=MAX_COLUMNS
                            prop:value=move || columns.get()
                            on:input=move |event| {
                                if let Ok(value) = event_target_value(&event).parse() {
                                    columns.set(value);
                                }
                            }/>
                    </label>
                    <label>{locale.text("Rows", "Linhas")}
                        <input type="number" min=MIN_ROWS max=MAX_ROWS
                            prop:value=move || rows.get()
                            on:input=move |event| {
                                if let Ok(value) = event_target_value(&event).parse() {
                                    rows.set(value);
                                }
                            }/>
                    </label>
                    <button type="button" class="terminal-secondary" on:click=resize
                        disabled=move || phase.get() != Phase::Attached>
                        {locale.text("Apply size", "Aplicar tamanho")}
                    </button>
                </div>
            </div>
            <pre id="lab-terminal-surface" class="terminal-surface" tabindex="0" role="log"
                aria-live="polite" aria-atomic="true" data-terminal-input data-terminal-output
                on:keydown=keyboard
                data-columns=move || columns.get()
                data-rows=move || rows.get()
                data-cursor-row=move || cursor_row.get()
                data-cursor-column=move || cursor_column.get()
                aria-label=locale.text(
                    "Laboratory terminal output and keyboard input",
                    "Saída e entrada pelo teclado do terminal do laboratório",
                )>{move || output.get()}</pre>
            <p class="terminal-keyboard-help">{locale.text(
                "Focus the terminal to type. Tab leaves terminal focus; Escape also leaves it. Clipboard and links from terminal output are disabled.",
                "Foque o terminal para digitar. Tab sai do foco do terminal; Escape também sai. A área de transferência e links da saída estão desabilitados.",
            )}</p>
            <noscript><p>{locale.text(
                "JavaScript is required for the terminal. You can still submit or refresh this laboratory with the native controls above.",
                "JavaScript é necessário para o terminal. Você ainda pode entregar ou atualizar este laboratório pelos controles nativos acima.",
            )}</p></noscript>
        </section>
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use super::{Locale, Phase, retry_delay, retry_fits, retryable_close};
    use js_sys::{ArrayBuffer, Uint8Array};
    use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
    use leptos::prelude::*;
    use std::{cell::RefCell, ops::Deref, rc::Rc, time::Duration};
    use terminal_protocol::{
        ClientControl, CloseReason, MAX_COLUMNS, MAX_CONTROL_BYTES, MAX_OUTPUT_FRAME_BYTES,
        MAX_ROWS, MIN_COLUMNS, MIN_ROWS, ResetReason, ResumeCursor, SUBPROTOCOL, ServerControl,
        TerminalState, TicketRequest, TicketResponse, WEBSOCKET_PATH, decode_output,
        decode_server_control, encode_input,
    };
    use terminal_renderer::TerminalRenderer;
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{
        AbortController, BinaryType, CloseEvent, Event, HtmlElement, KeyboardEvent, MessageEvent,
        Request, RequestCache, RequestInit, RequestMode, RequestRedirect, Response, WebSocket,
    };

    const SURFACE_ID: &str = "lab-terminal-surface";
    const MAX_TICKET_RESPONSE_BYTES: usize = 4_096;
    const MAX_PENDING_SEND_BYTES: usize = 32 * 1024;
    const TICKET_REQUEST_BOUND: Duration = Duration::from_secs(10);

    #[derive(Clone, Copy)]
    struct Ui {
        locale: Locale,
        phase: RwSignal<Phase>,
        output: RwSignal<String>,
        status: RwSignal<&'static str>,
        columns: RwSignal<u16>,
        rows: RwSignal<u16>,
        cursor_row: RwSignal<u16>,
        cursor_column: RwSignal<u16>,
    }

    #[derive(Default)]
    struct State {
        connection: Option<Connection>,
        renderer: TerminalRenderer,
        cursor: Option<ResumeCursor>,
        requested_resume: Option<ResumeCursor>,
        attached_generation: Option<String>,
        attached_seen: bool,
        awaiting_reset: bool,
        allow_initial_offset: bool,
        connection_notice: Option<&'static str>,
        automatic: bool,
        request_epoch: u64,
        request_abort: Option<AbortController>,
        connection_epoch: u64,
        retry_attempt: u8,
        retry_started_ms: Option<f64>,
        retry_handle: Option<TimeoutHandle>,
        connection_timeout: Option<TimeoutHandle>,
    }

    struct Connection {
        epoch: u64,
        socket: WebSocket,
        _open: Closure<dyn FnMut(Event)>,
        _message: Closure<dyn FnMut(MessageEvent)>,
        _error: Closure<dyn FnMut(Event)>,
        _close: Closure<dyn FnMut(CloseEvent)>,
        pagehide: Closure<dyn FnMut(Event)>,
    }

    enum TicketFailure {
        Retry {
            status: &'static str,
            retry_after: Option<Duration>,
        },
        Stop(&'static str),
    }

    impl Drop for Connection {
        fn drop(&mut self) {
            self.socket.set_onopen(None);
            self.socket.set_onmessage(None);
            self.socket.set_onerror(None);
            self.socket.set_onclose(None);
            if let Some(window) = web_sys::window() {
                let _ = window.remove_event_listener_with_callback(
                    "pagehide",
                    self.pagehide.as_ref().unchecked_ref(),
                );
            }
            let _ = self.socket.close();
        }
    }

    pub(super) struct Inner {
        attempt_id: String,
        csrf: String,
        ui: Ui,
        state: RefCell<State>,
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            let state = self.state.get_mut();
            if let Some(handle) = state.retry_handle.take() {
                handle.clear();
            }
            if let Some(handle) = state.connection_timeout.take() {
                handle.clear();
            }
            if let Some(controller) = state.request_abort.take() {
                controller.abort();
            }
            state.connection.take();
        }
    }

    #[derive(Clone)]
    pub(super) struct Client {
        inner: Rc<Inner>,
    }

    impl Deref for Client {
        type Target = Inner;

        fn deref(&self) -> &Self::Target {
            &self.inner
        }
    }

    impl Client {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn new(
            locale: Locale,
            attempt_id: String,
            csrf: String,
            phase: RwSignal<Phase>,
            output: RwSignal<String>,
            status: RwSignal<&'static str>,
            columns: RwSignal<u16>,
            rows: RwSignal<u16>,
            cursor_row: RwSignal<u16>,
            cursor_column: RwSignal<u16>,
        ) -> Self {
            Self {
                inner: Rc::new(Inner {
                    attempt_id,
                    csrf,
                    ui: Ui {
                        locale,
                        phase,
                        output,
                        status,
                        columns,
                        rows,
                        cursor_row,
                        cursor_column,
                    },
                    state: RefCell::new(State::default()),
                }),
            }
        }

        pub(super) fn connect(&self) {
            if self.ui.phase.get_untracked().active() {
                return;
            }
            self.reset_for_manual_connection();
            self.state.borrow_mut().automatic = true;
            self.start_ticket(false);
        }

        pub(super) fn disconnect(&self) {
            let connection = {
                let mut state = self.state.borrow_mut();
                stop_pending(&mut state);
                state.automatic = false;
                state.request_epoch = state.request_epoch.wrapping_add(1);
                state.cursor = None;
                state.requested_resume = None;
                state.connection.take()
            };
            if let Some(connection) = connection {
                let _ = send_control(&connection.socket, &ClientControl::Detach {});
                drop(connection);
            }
            self.ui.phase.set(Phase::Disconnected);
            self.ui.status.set(self.ui.locale.text(
                "Disconnected. Connect again for a new shell; working files remain.",
                "Desconectado. Conecte novamente para um novo shell; os arquivos de trabalho permanecem.",
            ));
        }

        pub(super) fn resize(&self) {
            if self.ui.phase.get_untracked() != Phase::Attached {
                return;
            }
            let columns = self.ui.columns.get_untracked();
            let rows = self.ui.rows.get_untracked();
            if !(MIN_COLUMNS..=MAX_COLUMNS).contains(&columns)
                || !(MIN_ROWS..=MAX_ROWS).contains(&rows)
            {
                self.ui.status.set(self.ui.locale.text(
                    "Choose a supported terminal size before applying it.",
                    "Escolha um tamanho compatível antes de aplicá-lo ao terminal.",
                ));
                return;
            }
            let control = ClientControl::Resize {
                cols: columns,
                rows,
            };
            let mut state = self.state.borrow_mut();
            let socket = state
                .connection
                .as_ref()
                .map(|connection| connection.socket.clone());
            let sent = socket
                .as_ref()
                .is_some_and(|socket| send_control(socket, &control).is_ok());
            if !sent {
                drop(state);
                if let Some(socket) = socket {
                    let _ = socket.close();
                }
                return;
            }
            if state.renderer.resize(rows, columns).is_err() {
                drop(state);
                self.stop_protocol();
                return;
            }
            let snapshot = state.renderer.snapshot();
            drop(state);
            update_snapshot(self.ui, snapshot);
        }

        pub(super) fn keydown(&self, event: KeyboardEvent) {
            if event.key() == "Tab" {
                return;
            }
            if event.key() == "Escape" {
                event.prevent_default();
                if let Some(target) = event.current_target()
                    && let Ok(element) = target.dyn_into::<HtmlElement>()
                {
                    let _ = element.blur();
                }
                return;
            }
            if self.ui.phase.get_untracked() != Phase::Attached {
                return;
            }
            let Some(payload) = keyboard_bytes(&event) else {
                return;
            };
            let Ok(frame) = encode_input(&payload) else {
                return;
            };
            let socket = self
                .state
                .borrow()
                .connection
                .as_ref()
                .map(|connection| connection.socket.clone());
            let sent = socket.as_ref().is_some_and(|socket| {
                can_send(socket, frame.len()) && socket.send_with_u8_array(&frame).is_ok()
            });
            if sent {
                event.prevent_default();
            } else if let Some(socket) = socket {
                let _ = socket.close();
            }
        }

        fn start_ticket(&self, resume: bool) {
            if resume && !self.retry_window_open() {
                self.stop_with_error(reconnect_exhausted(self.ui.locale));
                return;
            }
            let controller = match AbortController::new() {
                Ok(controller) => controller,
                Err(_) => {
                    self.stop_with_error(request_failed(self.ui.locale));
                    return;
                }
            };
            let epoch = {
                let mut state = self.state.borrow_mut();
                if !state.automatic {
                    return;
                }
                if let Some(handle) = state.retry_handle.take() {
                    handle.clear();
                }
                if let Some(previous) = state.request_abort.take() {
                    previous.abort();
                }
                state.request_epoch = state.request_epoch.wrapping_add(1);
                state.request_abort = Some(controller.clone());
                state.request_epoch
            };
            self.ui.phase.set(Phase::RequestingTicket);
            self.ui.status.set(if resume {
                self.ui.locale.text(
                    "Requesting a new ticket to restore the terminal…",
                    "Solicitando um novo ingresso para restaurar o terminal…",
                )
            } else {
                self.ui.locale.text(
                    "Requesting a short-lived terminal ticket…",
                    "Solicitando um ingresso temporário para o terminal…",
                )
            });

            let client = self.clone();
            spawn_local(async move {
                let result = client.request_ticket(controller).await;
                {
                    let mut state = client.state.borrow_mut();
                    if state.request_epoch != epoch || !state.automatic {
                        return;
                    }
                    state.request_abort.take();
                }
                match result {
                    Ok(ticket) if !resume || client.retry_window_open() => {
                        client.open(ticket, resume)
                    }
                    Ok(_) => client.stop_with_error(reconnect_exhausted(client.ui.locale)),
                    Err(TicketFailure::Retry {
                        status,
                        retry_after,
                    }) => client.schedule_retry(status, retry_after),
                    Err(TicketFailure::Stop(status)) => client.stop_with_error(status),
                }
            });
        }

        async fn request_ticket(
            &self,
            controller: AbortController,
        ) -> Result<TicketResponse, TicketFailure> {
            let body = serde_json::to_string(&TicketRequest {
                csrf: self.csrf.clone(),
            })
            .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            let options = RequestInit::new();
            options.set_method("POST");
            options.set_body(&JsValue::from_str(&body));
            options.set_mode(RequestMode::SameOrigin);
            options.set_redirect(RequestRedirect::Error);
            options.set_cache(RequestCache::NoStore);
            options.set_signal(Some(&controller.signal()));
            let url = format!("/api/lab-attempts/{}/terminal-tickets", self.attempt_id);
            let request = Request::new_with_str_and_init(&url, &options)
                .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            request
                .headers()
                .set("content-type", "application/json")
                .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            let window = web_sys::window()
                .ok_or_else(|| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            let abort = controller.clone();
            let timeout = set_timeout_with_handle(move || abort.abort(), TICKET_REQUEST_BOUND)
                .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            let fetched = JsFuture::from(window.fetch_with_request(&request)).await;
            timeout.clear();
            let response = fetched
                .map_err(|_| TicketFailure::Retry {
                    status: request_failed(self.ui.locale),
                    retry_after: None,
                })?
                .dyn_into::<Response>()
                .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            if response.status() != 201 {
                let retry_after = response
                    .headers()
                    .get("retry-after")
                    .ok()
                    .flatten()
                    .and_then(|value| value.trim().parse::<u64>().ok())
                    .map(Duration::from_secs);
                return Err(ticket_failure(
                    self.ui.locale,
                    response.status(),
                    retry_after,
                ));
            }
            let text = JsFuture::from(
                response
                    .text()
                    .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?,
            )
            .await
            .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))?
            .as_string()
            .ok_or_else(|| TicketFailure::Stop(request_failed(self.ui.locale)))?;
            if text.len() > MAX_TICKET_RESPONSE_BYTES {
                return Err(TicketFailure::Stop(request_failed(self.ui.locale)));
            }
            serde_json::from_str(&text)
                .map_err(|_| TicketFailure::Stop(request_failed(self.ui.locale)))
        }

        fn open(&self, ticket: TicketResponse, resume: bool) {
            if ticket.websocket_path != WEBSOCKET_PATH || ticket.protocol != SUBPROTOCOL {
                self.stop_with_error(self.ui.locale.text(
                    "The terminal service returned an incompatible protocol.",
                    "O serviço do terminal retornou um protocolo incompatível.",
                ));
                return;
            }
            let requested_resume = resume.then(|| self.state.borrow().cursor).flatten();
            let Ok(authenticate) = serde_json::to_string(&ClientControl::Authenticate {
                ticket: ticket.ticket,
                resume: requested_resume,
            }) else {
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            };
            if authenticate.len() > MAX_CONTROL_BYTES {
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            }
            let connection_bound = if resume {
                let Some(remaining) = self.retry_remaining() else {
                    self.stop_with_error(reconnect_exhausted(self.ui.locale));
                    return;
                };
                remaining.min(TICKET_REQUEST_BOUND)
            } else {
                TICKET_REQUEST_BOUND
            };
            let Some(window) = web_sys::window() else {
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            };
            let Ok(protocol) = window.location().protocol() else {
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            };
            let scheme = match protocol.as_str() {
                "https:" => "wss",
                "http:" => "ws",
                _ => {
                    self.stop_with_error(request_failed(self.ui.locale));
                    return;
                }
            };
            let Ok(host) = window.location().host() else {
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            };
            let url = format!("{scheme}://{host}{WEBSOCKET_PATH}");
            let Ok(socket) = WebSocket::new_with_str(&url, SUBPROTOCOL) else {
                self.schedule_retry(request_failed(self.ui.locale), None);
                return;
            };
            socket.set_binary_type(BinaryType::Arraybuffer);

            let epoch = {
                let mut state = self.state.borrow_mut();
                state.connection_epoch = state.connection_epoch.wrapping_add(1);
                state.requested_resume = requested_resume;
                state.attached_generation = None;
                state.attached_seen = false;
                state.awaiting_reset = false;
                state.allow_initial_offset = false;
                state.connection_notice = None;
                state.connection_epoch
            };

            let authentication = Rc::new(RefCell::new(Some(authenticate)));
            let open_authentication = Rc::clone(&authentication);
            let open_socket = socket.clone();
            let open_client = Rc::downgrade(&self.inner);
            let onopen = Closure::<dyn FnMut(Event)>::new(move |_| {
                let Some(client) = current_client(&open_client, epoch) else {
                    return;
                };
                if open_socket.protocol() != SUBPROTOCOL {
                    client.stop_with_error(client.ui.locale.text(
                        "The terminal service returned an incompatible protocol.",
                        "O serviço do terminal retornou um protocolo incompatível.",
                    ));
                    let _ = open_socket.close();
                    return;
                }
                let Some(authentication) = open_authentication.borrow_mut().take() else {
                    let _ = open_socket.close();
                    return;
                };
                if open_socket.send_with_str(&authentication).is_err() {
                    let _ = open_socket.close();
                } else {
                    client.ui.status.set(
                        client
                            .ui
                            .locale
                            .text("Authenticating the terminal…", "Autenticando o terminal…"),
                    );
                }
            });

            let message_client = Rc::downgrade(&self.inner);
            let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                let Some(client) = current_client(&message_client, epoch) else {
                    return;
                };
                let data = event.data();
                if data.is_string() {
                    let message = data.unchecked_into::<js_sys::JsString>();
                    if message.length() as usize > MAX_CONTROL_BYTES {
                        client.stop_protocol();
                        return;
                    }
                    let message: String = message.into();
                    handle_control(&client, epoch, &message);
                } else if let Ok(buffer) = data.dyn_into::<ArrayBuffer>() {
                    let bytes = Uint8Array::new(&buffer);
                    if bytes.length() as usize > MAX_OUTPUT_FRAME_BYTES {
                        client.stop_protocol();
                        return;
                    }
                    let bytes = bytes.to_vec();
                    handle_output(&client, epoch, &bytes);
                } else {
                    client.stop_protocol();
                }
            });

            let error_client = Rc::downgrade(&self.inner);
            let error_socket = socket.clone();
            let onerror = Closure::<dyn FnMut(Event)>::new(move |_| {
                if current_client(&error_client, epoch).is_some() {
                    let _ = error_socket.close();
                }
            });

            let close_client = Rc::downgrade(&self.inner);
            let onclose = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
                if let Some(client) = current_client(&close_client, epoch) {
                    if !client.state.borrow().automatic {
                        return;
                    }
                    if retryable_close(event.code()) {
                        client.transport_lost();
                    } else {
                        let (phase, status) = match event.code() {
                            4410 => (
                                Phase::Closed,
                                close_status(client.ui.locale, CloseReason::AttemptExpired),
                            ),
                            4401 => (
                                Phase::Error,
                                close_status(client.ui.locale, CloseReason::AuthorizationFailed),
                            ),
                            1008 => (Phase::Error, invalid_frame(client.ui.locale)),
                            _ => (
                                Phase::Error,
                                client.ui.locale.text(
                                    "The terminal was closed and will not reconnect automatically.",
                                    "O terminal foi fechado e não será reconectado automaticamente.",
                                ),
                            ),
                        };
                        client.stop_terminal(phase, status);
                    }
                }
            });

            let page_client = Rc::downgrade(&self.inner);
            let pagehide = Closure::<dyn FnMut(Event)>::new(move |_| {
                if let Some(inner) = page_client.upgrade() {
                    Client { inner }.page_hidden();
                }
            });

            socket.set_onopen(Some(onopen.as_ref().unchecked_ref()));
            socket.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
            socket.set_onerror(Some(onerror.as_ref().unchecked_ref()));
            socket.set_onclose(Some(onclose.as_ref().unchecked_ref()));
            if window
                .add_event_listener_with_callback("pagehide", pagehide.as_ref().unchecked_ref())
                .is_err()
            {
                let _ = socket.close();
                self.stop_with_error(request_failed(self.ui.locale));
                return;
            }
            self.ui.phase.set(Phase::Connecting);
            self.ui.status.set(self.ui.locale.text(
                "Opening the isolated terminal…",
                "Abrindo o terminal isolado…",
            ));
            let previous = self.state.borrow_mut().connection.replace(Connection {
                epoch,
                socket,
                _open: onopen,
                _message: onmessage,
                _error: onerror,
                _close: onclose,
                pagehide,
            });
            drop(previous);
            let weak = Rc::downgrade(&self.inner);
            match set_timeout_with_handle(
                move || {
                    if let Some(client) = current_client(&weak, epoch)
                        && let Some(socket) = client
                            .state
                            .borrow()
                            .connection
                            .as_ref()
                            .map(|connection| connection.socket.clone())
                    {
                        let _ = socket.close();
                    }
                },
                connection_bound,
            ) {
                Ok(handle) => self.state.borrow_mut().connection_timeout = Some(handle),
                Err(_) => self.stop_with_error(request_failed(self.ui.locale)),
            }
        }

        fn transport_lost(&self) {
            {
                let mut state = self.state.borrow_mut();
                if !state.automatic {
                    return;
                }
                if let Some(handle) = state.connection_timeout.take() {
                    handle.clear();
                }
                state.connection_epoch = state.connection_epoch.wrapping_add(1);
            }
            self.schedule_retry(
                self.ui.locale.text(
                    "Connection interrupted. Restoring the terminal…",
                    "Conexão interrompida. Restaurando o terminal…",
                ),
                None,
            );
        }

        fn schedule_retry(&self, status: &'static str, retry_after: Option<Duration>) {
            let now = performance_now();
            let mut state = self.state.borrow_mut();
            if !state.automatic {
                return;
            }
            let started = *state.retry_started_ms.get_or_insert(now);
            let elapsed = Duration::from_secs_f64(((now - started).max(0.0)) / 1_000.0);
            let jitter = (850.0 + js_sys::Math::random() * 300.0).round() as u16;
            let delay = retry_delay(state.retry_attempt, jitter, retry_after);
            if !retry_fits(elapsed, delay) {
                state.automatic = false;
                drop(state);
                self.ui.phase.set(Phase::Error);
                self.ui.status.set(reconnect_exhausted(self.ui.locale));
                return;
            }
            state.retry_attempt = state.retry_attempt.saturating_add(1);
            if let Some(handle) = state.retry_handle.take() {
                handle.clear();
            }
            let weak = Rc::downgrade(&self.inner);
            let Ok(handle) = set_timeout_with_handle(
                move || {
                    if let Some(inner) = weak.upgrade() {
                        Client { inner }.start_ticket(true);
                    }
                },
                delay,
            ) else {
                state.automatic = false;
                drop(state);
                self.ui.phase.set(Phase::Error);
                self.ui.status.set(request_failed(self.ui.locale));
                return;
            };
            state.retry_handle = Some(handle);
            drop(state);
            self.ui.phase.set(Phase::Reconnecting);
            self.ui.status.set(status);
        }

        fn mark_connected(&self) {
            let mut state = self.state.borrow_mut();
            if let Some(handle) = state.retry_handle.take() {
                handle.clear();
            }
            if let Some(handle) = state.connection_timeout.take() {
                handle.clear();
            }
            state.retry_attempt = 0;
            state.retry_started_ms = None;
            let notice = state.connection_notice.take();
            drop(state);
            self.ui.phase.set(Phase::Attached);
            self.ui
                .status
                .set(notice.unwrap_or_else(|| self.ui.locale.text("Connected.", "Conectado.")));
            focus_surface();
        }

        fn stop_protocol(&self) {
            self.stop_with_error(invalid_frame(self.ui.locale));
        }

        fn stop_with_error(&self, message: &'static str) {
            let socket = {
                let mut state = self.state.borrow_mut();
                stop_pending(&mut state);
                state.automatic = false;
                state
                    .connection
                    .as_ref()
                    .map(|connection| connection.socket.clone())
            };
            self.ui.phase.set(Phase::Error);
            self.ui.status.set(message);
            if let Some(socket) = socket {
                let _ = socket.close();
            }
        }

        fn stop_terminal(&self, phase: Phase, message: &'static str) {
            let socket = {
                let mut state = self.state.borrow_mut();
                stop_pending(&mut state);
                state.automatic = false;
                state
                    .connection
                    .as_ref()
                    .map(|connection| connection.socket.clone())
            };
            self.ui.phase.set(phase);
            self.ui.status.set(message);
            if let Some(socket) = socket {
                let _ = socket.close();
            }
        }

        fn page_hidden(&self) {
            let mut state = self.state.borrow_mut();
            stop_pending(&mut state);
            state.automatic = false;
            if let Some(connection) = state.connection.as_ref() {
                let _ = send_control(&connection.socket, &ClientControl::Detach {});
                let _ = connection.socket.close();
            }
        }

        fn reset_for_manual_connection(&self) {
            let previous = {
                let mut state = self.state.borrow_mut();
                stop_pending(&mut state);
                state.request_epoch = state.request_epoch.wrapping_add(1);
                state.renderer.reset();
                state.cursor = None;
                state.requested_resume = None;
                state.attached_generation = None;
                state.attached_seen = false;
                state.awaiting_reset = false;
                state.allow_initial_offset = false;
                state.connection_notice = None;
                state.retry_attempt = 0;
                state.retry_started_ms = None;
                state.connection.take()
            };
            drop(previous);
            self.ui.output.set(String::new());
            self.ui.cursor_row.set(0);
            self.ui.cursor_column.set(0);
        }

        fn retry_window_open(&self) -> bool {
            self.retry_remaining().is_some()
        }

        fn retry_remaining(&self) -> Option<Duration> {
            let now = performance_now();
            let started = self.state.borrow().retry_started_ms?;
            let elapsed = Duration::from_secs_f64(((now - started).max(0.0)) / 1_000.0);
            super::RECONNECT_WINDOW
                .checked_sub(elapsed)
                .filter(|remaining| !remaining.is_zero())
        }
    }

    fn handle_control(client: &Client, _epoch: u64, message: &str) {
        if message.len() > MAX_CONTROL_BYTES {
            client.stop_protocol();
            return;
        }
        let Ok(control) = decode_server_control(message.as_bytes()) else {
            client.stop_protocol();
            return;
        };
        match control {
            ServerControl::Attached {
                terminal_generation,
                ..
            } => {
                let mut state = client.state.borrow_mut();
                if state.attached_seen {
                    drop(state);
                    client.stop_protocol();
                    return;
                }
                state.attached_seen = true;
                state.attached_generation = Some(terminal_generation.to_string());
                match state.requested_resume {
                    Some(cursor) if cursor.terminal_generation == terminal_generation => {
                        state.cursor = Some(cursor);
                    }
                    Some(_) => state.awaiting_reset = true,
                    None => {
                        state.cursor = Some(ResumeCursor {
                            terminal_generation,
                            next_output_offset: 0,
                        });
                    }
                }
                drop(state);
            }
            ServerControl::Reset {
                terminal_generation,
                reason,
            } => {
                let mut state = client.state.borrow_mut();
                if !state.attached_seen
                    || state.attached_generation.as_deref()
                        != Some(terminal_generation.to_string().as_str())
                {
                    drop(state);
                    client.stop_protocol();
                    return;
                }
                state.renderer.reset();
                state.cursor = Some(ResumeCursor {
                    terminal_generation,
                    next_output_offset: 0,
                });
                state.awaiting_reset = false;
                state.allow_initial_offset = reason == ResetReason::OutputUnavailable;
                state.connection_notice = Some(match reason {
                    ResetReason::OutputUnavailable => client.ui.locale.text(
                        "Earlier terminal output is unavailable. The current shell remains connected.",
                        "A saída anterior do terminal não está disponível. O shell atual permanece conectado.",
                    ),
                    ResetReason::ShellRestarted => client.ui.locale.text(
                        "The shell restarted. Working files remain in the laboratory.",
                        "O shell reiniciou. Os arquivos de trabalho permanecem no laboratório.",
                    ),
                });
                drop(state);
                client.ui.output.set(String::new());
                client.ui.cursor_row.set(0);
                client.ui.cursor_column.set(0);
            }
            ServerControl::State {
                state: TerminalState::Connected,
            } => {
                let valid = {
                    let state = client.state.borrow();
                    state.attached_seen && !state.awaiting_reset && state.cursor.is_some()
                };
                if valid {
                    client.mark_connected();
                } else {
                    client.stop_protocol();
                }
            }
            ServerControl::State {
                state: TerminalState::Sealing,
            } => {
                client.stop_terminal(
                    Phase::Closed,
                    client.ui.locale.text(
                        "The terminal is closed while the laboratory submission is prepared.",
                        "O terminal está fechado enquanto a entrega do laboratório é preparada.",
                    ),
                );
            }
            ServerControl::Closed { code } => {
                let phase = match code {
                    CloseReason::ShellExited | CloseReason::AttemptExpired => Phase::Closed,
                    _ => Phase::Error,
                };
                client.stop_terminal(phase, close_status(client.ui.locale, code));
            }
        }
    }

    fn handle_output(client: &Client, _epoch: u64, bytes: &[u8]) {
        let Ok(frame) = decode_output(bytes) else {
            client.stop_protocol();
            return;
        };
        if client.ui.phase.get_untracked() != Phase::Attached {
            client.stop_protocol();
            return;
        }
        let generation = frame.generation.to_string();
        let mut locked = client.state.borrow_mut();
        let Some(mut cursor) = locked.cursor else {
            drop(locked);
            client.stop_protocol();
            return;
        };
        if locked.allow_initial_offset {
            cursor.next_output_offset = frame.offset;
            locked.allow_initial_offset = false;
        }
        if cursor.terminal_generation.to_string() != generation
            || cursor.next_output_offset != frame.offset
        {
            drop(locked);
            client.stop_protocol();
            return;
        }
        if locked.renderer.process(frame.bytes).is_err() {
            drop(locked);
            client.stop_protocol();
            return;
        }
        let Some(next_offset) = frame.offset.checked_add(frame.bytes.len() as u64) else {
            drop(locked);
            client.stop_protocol();
            return;
        };
        cursor.next_output_offset = next_offset;
        locked.cursor = Some(cursor);
        let snapshot = locked.renderer.snapshot();
        drop(locked);
        update_snapshot(client.ui, snapshot);
        scroll_surface();
    }

    fn update_snapshot(ui: Ui, snapshot: terminal_renderer::TextSnapshot) {
        ui.output.set(snapshot.text().to_owned());
        ui.cursor_row.set(snapshot.cursor().row());
        ui.cursor_column.set(snapshot.cursor().column());
        ui.rows.set(snapshot.rows());
        ui.columns.set(snapshot.columns());
    }

    fn current_client(weak: &std::rc::Weak<Inner>, epoch: u64) -> Option<Client> {
        let inner = weak.upgrade()?;
        let state = inner.state.borrow();
        let current = state.connection_epoch == epoch
            && state
                .connection
                .as_ref()
                .is_some_and(|connection| connection.epoch == epoch);
        drop(state);
        current.then_some(Client { inner })
    }

    fn stop_pending(state: &mut State) {
        if let Some(handle) = state.retry_handle.take() {
            handle.clear();
        }
        if let Some(controller) = state.request_abort.take() {
            controller.abort();
        }
        if let Some(handle) = state.connection_timeout.take() {
            handle.clear();
        }
    }

    fn performance_now() -> f64 {
        web_sys::window()
            .and_then(|window| window.performance())
            .map(|performance| performance.now())
            .unwrap_or_else(js_sys::Date::now)
    }

    fn send_control(socket: &WebSocket, control: &ClientControl) -> Result<(), ()> {
        let message = serde_json::to_string(control).map_err(|_| ())?;
        if message.len() > MAX_CONTROL_BYTES || !can_send(socket, message.len()) {
            return Err(());
        }
        socket.send_with_str(&message).map_err(|_| ())
    }

    fn can_send(socket: &WebSocket, size: usize) -> bool {
        socket.ready_state() == WebSocket::OPEN
            && (socket.buffered_amount() as usize).saturating_add(size) <= MAX_PENDING_SEND_BYTES
    }

    fn keyboard_bytes(event: &KeyboardEvent) -> Option<Vec<u8>> {
        let key = event.key();
        let bytes = match key.as_str() {
            "Enter" => vec![b'\r'],
            "Backspace" => vec![0x7f],
            "ArrowUp" => b"\x1b[A".to_vec(),
            "ArrowDown" => b"\x1b[B".to_vec(),
            "ArrowRight" => b"\x1b[C".to_vec(),
            "ArrowLeft" => b"\x1b[D".to_vec(),
            "Home" => b"\x1b[H".to_vec(),
            "End" => b"\x1b[F".to_vec(),
            "Delete" => b"\x1b[3~".to_vec(),
            _ if event.ctrl_key() && !event.alt_key() && !event.meta_key() => {
                let mut chars = key.chars();
                let character = chars.next()?;
                if chars.next().is_some() || !character.is_ascii_alphabetic() {
                    return None;
                }
                vec![(character.to_ascii_uppercase() as u8) & 0x1f]
            }
            _ if !event.ctrl_key() && !event.alt_key() && !event.meta_key() => {
                let mut chars = key.chars();
                chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                key.into_bytes()
            }
            _ => return None,
        };
        Some(bytes)
    }

    fn focus_surface() {
        if let Some(document) = web_sys::window().and_then(|window| window.document())
            && let Some(element) = document.get_element_by_id(SURFACE_ID)
            && let Ok(element) = element.dyn_into::<HtmlElement>()
        {
            let _ = element.focus();
        }
    }

    fn scroll_surface() {
        if let Some(document) = web_sys::window().and_then(|window| window.document())
            && let Some(element) = document.get_element_by_id(SURFACE_ID)
            && let Ok(element) = element.dyn_into::<HtmlElement>()
        {
            element.set_scroll_top(element.scroll_height());
        }
    }

    fn request_failed(locale: Locale) -> &'static str {
        locale.text(
            "The terminal could not be opened. Try connecting again.",
            "Não foi possível abrir o terminal. Tente conectar novamente.",
        )
    }

    fn reconnect_exhausted(locale: Locale) -> &'static str {
        locale.text(
            "The terminal could not be restored within one minute. Connect again when ready.",
            "Não foi possível restaurar o terminal em um minuto. Conecte novamente quando estiver pronto.",
        )
    }

    fn ticket_failure(locale: Locale, status: u16, retry_after: Option<Duration>) -> TicketFailure {
        let message = match status {
            401 | 403 | 404 => locale.text(
                "Your terminal authorization is no longer valid. Reload the laboratory.",
                "Sua autorização para o terminal não é mais válida. Recarregue o laboratório.",
            ),
            423 => locale.text(
                "The terminal is not available in the laboratory's current state.",
                "O terminal não está disponível no estado atual do laboratório.",
            ),
            409 => locale.text(
                "Waiting for the previous terminal connection to be released…",
                "Aguardando a liberação da conexão anterior do terminal…",
            ),
            429 => locale.text(
                "Terminal capacity is busy. Retrying within the reconnect window…",
                "A capacidade do terminal está ocupada. Nova tentativa dentro da janela de reconexão…",
            ),
            _ => request_failed(locale),
        };
        if status == 409 || status == 429 || status == 408 || (500..=599).contains(&status) {
            TicketFailure::Retry {
                status: message,
                retry_after: (status == 429).then_some(retry_after).flatten(),
            }
        } else {
            TicketFailure::Stop(message)
        }
    }

    fn invalid_frame(locale: Locale) -> &'static str {
        locale.text(
            "The terminal received an invalid response and was disconnected.",
            "O terminal recebeu uma resposta inválida e foi desconectado.",
        )
    }

    fn close_status(locale: Locale, reason: CloseReason) -> &'static str {
        match reason {
            CloseReason::AttemptExpired => locale.text(
                "The laboratory runtime expired and the terminal was closed.",
                "O ambiente do laboratório expirou e o terminal foi fechado.",
            ),
            CloseReason::ShellExited => locale.text(
                "The shell exited. Connect again to start a new shell; working files remain.",
                "O shell terminou. Conecte novamente para iniciar outro shell; os arquivos de trabalho permanecem.",
            ),
            CloseReason::AuthorizationFailed => locale.text(
                "Terminal authorization failed. Reload the laboratory before trying again.",
                "A autorização do terminal falhou. Recarregue o laboratório antes de tentar novamente.",
            ),
            _ => locale.text(
                "The terminal service closed the connection. Try connecting again.",
                "O serviço do terminal encerrou a conexão. Tente conectar novamente.",
            ),
        }
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn ready_terminal_has_accessible_controls_without_rendering_the_csrf_secret() {
        let html = view! {
            <Terminal locale=Locale::English attempt_id="attempt-id".into() csrf="secret-csrf".into()/>
        }
        .to_html();

        assert!(html.contains("data-terminal-ready=\"true\""));
        assert!(html.contains("data-terminal-connect"));
        assert!(html.contains("data-terminal-output"));
        assert!(html.contains("data-terminal-input"));
        assert!(html.contains("id=\"lab-terminal\""));
        assert!(html.contains("data-terminal-state=\"disconnected\""));
        assert!(html.contains("tabindex=\"0\""));
        assert!(html.contains("Connect terminal"));
        assert!(!html.contains("secret-csrf"));
    }

    #[test]
    fn reconnect_backoff_is_bounded_and_respects_retry_after() {
        assert_eq!(retry_delay(0, 1_000, None), Duration::from_secs(1));
        assert_eq!(retry_delay(1, 1_000, None), Duration::from_secs(2));
        assert_eq!(retry_delay(2, 1_000, None), Duration::from_secs(4));
        assert_eq!(retry_delay(3, 1_000, None), Duration::from_secs(8));
        assert_eq!(retry_delay(8, 1_000, None), Duration::from_secs(10));
        assert_eq!(
            retry_delay(0, 1_000, Some(Duration::from_secs(7))),
            Duration::from_secs(7)
        );
        assert_eq!(
            retry_delay(0, 1_150, Some(Duration::from_secs(30))),
            Duration::from_secs(30)
        );
        assert!(!retry_fits(
            Duration::ZERO,
            retry_delay(0, 1_000, Some(Duration::from_secs(60)))
        ));
    }

    #[test]
    fn reconnect_budget_never_schedules_at_or_after_sixty_seconds() {
        assert!(retry_fits(Duration::from_secs(50), Duration::from_secs(9)));
        assert!(!retry_fits(
            Duration::from_secs(50),
            Duration::from_secs(10)
        ));
        assert!(!retry_fits(
            Duration::from_secs(61),
            Duration::from_millis(1)
        ));
    }

    #[test]
    fn reconnect_only_retries_transport_or_service_closes() {
        assert!(retryable_close(1006));
        assert!(retryable_close(1012));
        assert!(!retryable_close(1000));
        assert!(!retryable_close(1008));
        assert!(!retryable_close(4401));
        assert!(!retryable_close(4409));
        assert!(!retryable_close(4410));
    }
}
