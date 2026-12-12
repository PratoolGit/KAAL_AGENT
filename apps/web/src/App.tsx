import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";

type Page = "chat" | "tasks" | "approvals" | "memory" | "integrations" | "devices" | "settings";
type Message = { role: "user" | "assistant"; content: string };
type ApiEnvelope<T> = { success: boolean; data?: T; error?: { code: string; message: string } };
type TaskStep = { id: string; step_order: number; title: string; description: string; status: string; risk_level: string; environment: string; requires_approval: boolean; tool_id?: string | null; output?: unknown; error_code?: string | null };
type Task = { id: string; objective: string; status: string; created_at?: string; plan: { summary?: string; steps?: Array<{ title: string; description: string; risk: string; environment: string; requiresApproval: boolean }> }; pause_reason?: string; steps?: TaskStep[] };
type TaskEvent = { id: string; event_type: string; message: string; created_at: string; metadata?: Record<string, unknown> };
type Memory = { id: string; category: string; content: string; importance: number; updatedAt: string };
type Approval = { id: string; task_id: string; action_hash: string; title: string; description: string; proposed_action?: string; risk_level: string; expires_at: string; tool_id?: string | null; tool_input?: Record<string, unknown> | null };
type Status = { identity: { name: string; version: string }; routingMode: string; providers: Array<{ id: string; name: string; model: string; configured: boolean; enabled: boolean }>; capabilities: Record<string, boolean | string> };

const API_URL = (import.meta.env.VITE_KAAL_API_URL as string | undefined) ?? "http://localhost:3001";
const nav: Array<{ id: Page; label: string; icon: string }> = [
  { id: "chat", label: "Assistant", icon: "✳" },
  { id: "tasks", label: "Tasks", icon: "◫" },
  { id: "approvals", label: "Approvals", icon: "◇" },
  { id: "memory", label: "Memory", icon: "⌘" },
  { id: "integrations", label: "Integrations", icon: "⟡" },
  { id: "devices", label: "Devices", icon: "▣" },
  { id: "settings", label: "Settings", icon: "⚙" }
];

function useKaalApi(token: string) {
  return useCallback(async <T,>(path: string, init: RequestInit = {}): Promise<T> => {
    const response = await fetch(`${API_URL}/api/v1${path}`, {
      ...init,
      headers: { "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}), ...(init.headers ?? {}) }
    });
    const payload = await response.json() as ApiEnvelope<T>;
    if (!response.ok || !payload.success) throw new Error(payload.error?.message ?? `Request failed (${response.status})`);
    return payload.data as T;
  }, [token]);
}

function App() {
  const [token, setToken] = useState(() => sessionStorage.getItem("kaal-api-token") ?? "");
  const [page, setPage] = useState<Page>("chat");
  const [status, setStatus] = useState<Status | null>(null);
  const [connected, setConnected] = useState(false);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState("");
  const [showConnection, setShowConnection] = useState(!token);
  const [desktopMode, setDesktopMode] = useState(false);
  const api = useKaalApi(token);

  const notify = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => setToast(""), 3600);
  }, []);

  const refreshStatus = useCallback(async () => {
    if (!token) return;
    try {
      const next = await api<Status>("/status");
      setStatus(next);
      setConnected(true);
    } catch (error) {
      setConnected(false);
      setStatus(null);
      notify(error instanceof Error ? error.message : "Could not connect to KAAL API");
    }
  }, [api, token, notify]);

  useEffect(() => {
    void refreshStatus();
    const retry = window.setInterval(() => {
      if (token && !connected) void refreshStatus();
    }, 1800);
    return () => window.clearInterval(retry);
  }, [refreshStatus, token, connected]);
  useEffect(() => {
    if (token) return;
    void invoke<string>("get_bootstrap_token")
      .then(value => {
        if (!value || value.length < 32) return;
        setDesktopMode(true);
        sessionStorage.setItem("kaal-api-token", value);
        setToken(value);
        setShowConnection(false);
      })
      .catch(() => undefined);
  }, [token]);
  const onProviderConfigured = useCallback(() => {
    setConnected(false);
    setStatus(null);
  }, []);

  useEffect(() => {
    const navigate = (event: Event) => { const next = (event as CustomEvent<Page>).detail; if (nav.some((item) => item.id === next)) setPage(next); };
    window.addEventListener("kaal:navigate", navigate);
    return () => window.removeEventListener("kaal:navigate", navigate);
  }, []);
  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const googleResult = params.get("google");
    if (!googleResult) return;
    setPage("integrations");
    notify(googleResult === "connected" ? "Google Workspace connected securely." : "Google connection was not completed.");
    params.delete("google");
    const query = params.toString();
    window.history.replaceState({}, "", `${window.location.pathname}${query ? `?${query}` : ""}${window.location.hash}`);
  }, [notify]);

  function saveToken(value: string) {
    const clean = value.trim();
    sessionStorage.setItem("kaal-api-token", clean);
    setToken(clean);
    setShowConnection(false);
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand-lockup">
          <div className="brand-mark"><span>Κ</span><i /></div>
          <div><div className="brand-name">KAAL</div><div className="brand-caption">PERSONAL INTELLIGENCE</div></div>
        </div>
        <div className="workspace-switcher"><div className="workspace-avatar">P</div><div className="workspace-copy"><strong>Personal workspace</strong><span>Owner workspace</span></div><span className="chevron">⌄</span></div>
        <div className="nav-label">WORKSPACE</div>
        <nav className="main-nav" aria-label="Main navigation">
          {nav.map((item) => <button key={item.id} className={`nav-item ${page === item.id ? "active" : ""}`} onClick={() => setPage(item.id)}><span className="nav-icon">{item.icon}</span><span>{item.label}</span>{item.id === "approvals" ? <span className="nav-dot" /> : null}</button>)}
        </nav>
        <div className="sidebar-bottom">
          <div className="identity-card"><div className="identity-orbit">✳</div><div><strong>Always learning.</strong><span>Always on your side.</span></div></div>
          <div className="connection-line"><span className={`status-led ${connected ? "online" : "offline"}`} />{connected ? "KAAL is connected" : "API not connected"}</div>
          <div className="sidebar-foot">KAAL ALPHA <span>0.1.0</span></div>
        </div>
      </aside>

      <main className="main-area">
        <header className="topbar">
          <div className="breadcrumb"><span>Workspace</span><b>/</b><strong>{nav.find((item) => item.id === page)?.label}</strong></div>
          <div className="topbar-actions">
            <div className="mode-chip"><span className="pulse" />{status?.routingMode === "auto" ? "AUTO ROUTING" : "KAAL"}</div>
            <button className="icon-button" aria-label="Connection settings" onClick={() => setShowConnection(true)}>⌁</button>
            <div className="user-avatar">P</div>
          </div>
        </header>

        {!connected && !showConnection ? <div className="connection-banner"><span>Connect to the KAAL API to begin.</span><button onClick={() => setShowConnection(true)}>Configure connection <b>↗</b></button></div> : null}
        {page === "chat" ? <ChatPage api={api} connected={connected} busy={busy} setBusy={setBusy} notify={notify} /> : null}
        {page === "tasks" ? <TasksPage api={api} connected={connected} busy={busy} setBusy={setBusy} notify={notify} /> : null}
        {page === "approvals" ? <ApprovalsPage api={api} connected={connected} notify={notify} /> : null}
        {page === "memory" ? <MemoryPage api={api} connected={connected} notify={notify} /> : null}
        {page === "integrations" ? <IntegrationsPage api={api} connected={connected} notify={notify} /> : null}
        {page === "devices" ? <DevicesPage api={api} connected={connected} notify={notify} /> : null}
        {page === "settings" ? <SettingsPage status={status} connected={connected} onReconnect={() => setShowConnection(true)} desktopMode={desktopMode} onProviderConfigured={onProviderConfigured} /> : null}
      </main>

      {showConnection ? <ConnectionModal initialToken={token} onClose={() => setShowConnection(false)} onSave={saveToken} /> : null}
      {toast ? <div className="toast" role="status">{toast}</div> : null}
    </div>
  );
}

function PageHeading({ eyebrow, title, subtitle, action }: { eyebrow: string; title: string; subtitle: string; action?: ReactNode }) {
  return <div className="page-heading"><div><div className="eyebrow">{eyebrow}</div><h1>{title}</h1><p>{subtitle}</p></div>{action ? <div className="heading-action">{action}</div> : null}</div>;
}


type VoicePhase = "idle" | "listening" | "thinking" | "speaking" | "transcribed" | "unsupported";
type SpeechRecognitionResultLike = { isFinal: boolean; 0?: { transcript?: string } };
type SpeechRecognitionEventLike = { resultIndex: number; results: ArrayLike<SpeechRecognitionResultLike> };
type SpeechRecognitionLike = {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  onresult: ((event: SpeechRecognitionEventLike) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
  abort: () => void;
};
type SpeechRecognitionConstructor = new () => SpeechRecognitionLike;
type SpeechWindow = Window & { SpeechRecognition?: SpeechRecognitionConstructor; webkitSpeechRecognition?: SpeechRecognitionConstructor };

function useVoiceControls(onTranscript: (text: string, live: boolean) => void, notify: (message: string) => void) {
  const [phase, setPhase] = useState<VoicePhase>("idle");
  const [liveTalk, setLiveTalk] = useState(false);
  const [interimTranscript, setInterimTranscript] = useState("");
  const [voices, setVoices] = useState<SpeechSynthesisVoice[]>([]);
  const [voiceName, setVoiceName] = useState("");
  const [language, setLanguage] = useState("en-IN");
  const [rate, setRate] = useState(1);
  const recognitionRef = useRef<SpeechRecognitionLike | null>(null);
  const liveRef = useRef(false);
  const phaseRef = useRef<VoicePhase>("idle");
  const transcriptRef = useRef(onTranscript);
  transcriptRef.current = onTranscript;

  const setPhaseSafe = (next: VoicePhase) => {
    phaseRef.current = next;
    setPhase(next);
  };
  const recognitionSupported = typeof window !== "undefined" &&
    Boolean((window as SpeechWindow).SpeechRecognition || (window as SpeechWindow).webkitSpeechRecognition);
  const synthesisSupported = typeof window !== "undefined" && "speechSynthesis" in window;

  useEffect(() => {
    const savedLanguage = window.localStorage.getItem("kaal-voice-language");
    const savedVoice = window.localStorage.getItem("kaal-voice-name");
    const savedRate = Number(window.localStorage.getItem("kaal-voice-rate"));
    if (savedLanguage) setLanguage(savedLanguage);
    if (savedVoice) setVoiceName(savedVoice);
    if (Number.isFinite(savedRate) && savedRate >= 0.7 && savedRate <= 1.4) setRate(savedRate);
  }, []);

  useEffect(() => {
    window.localStorage.setItem("kaal-voice-language", language);
    window.localStorage.setItem("kaal-voice-name", voiceName);
    window.localStorage.setItem("kaal-voice-rate", String(rate));
  }, [language, voiceName, rate]);

  useEffect(() => {
    if (!synthesisSupported) return;
    const updateVoices = () => setVoices(window.speechSynthesis.getVoices());
    updateVoices();
    window.speechSynthesis.onvoiceschanged = updateVoices;
    return () => { window.speechSynthesis.onvoiceschanged = null; };
  }, [synthesisSupported]);

  const startListening = useCallback((continuous: boolean) => {
    const speechWindow = window as SpeechWindow;
    const Recognition = speechWindow.SpeechRecognition ?? speechWindow.webkitSpeechRecognition;
    if (!Recognition) {
      setPhaseSafe("unsupported");
      notify("Speech recognition is not available in this browser. You can still type and use voice playback.");
      return;
    }
    if (recognitionRef.current) return;
    const recognition = new Recognition();
    recognition.lang = language;
    recognition.continuous = continuous;
    recognition.interimResults = true;
    recognition.onresult = (event) => {
      let finalText = "";
      let interimText = "";
      for (let index = event.resultIndex; index < event.results.length; index += 1) {
        const item = event.results[index];
        const text = item?.[0]?.transcript?.trim() ?? "";
        if (item?.isFinal && text) finalText += (finalText ? " " : "") + text;
        else if (text) interimText += (interimText ? " " : "") + text;
      }
      setInterimTranscript(interimText);
      if (!finalText) return;
      setInterimTranscript("");
      if (liveRef.current) {
        setPhaseSafe("thinking");
        recognition.stop();
        transcriptRef.current(finalText, true);
      } else {
        setPhaseSafe("transcribed");
        recognition.stop();
        transcriptRef.current(finalText, false);
      }
    };
    recognition.onerror = (event) => {
      if (event.error === "no-speech" && liveRef.current) {
        setPhaseSafe("listening");
        return;
      }
      if (event.error === "aborted") return;
      if (liveRef.current) {
        liveRef.current = false;
        setLiveTalk(false);
      }
      setPhaseSafe("idle");
      notify("Microphone or speech service error: " + event.error);
    };
    recognition.onend = () => {
      if (recognitionRef.current === recognition) recognitionRef.current = null;
      if (liveRef.current && phaseRef.current === "listening") {
        window.setTimeout(() => {
          if (liveRef.current && phaseRef.current === "listening" && !recognitionRef.current) startListening(true);
        }, 300);
      } else if (phaseRef.current === "listening" || phaseRef.current === "transcribed") {
        setPhaseSafe("idle");
      }
    };
    recognitionRef.current = recognition;
    setInterimTranscript("");
    setPhaseSafe("listening");
    try {
      recognition.start();
    } catch (error) {
      recognitionRef.current = null;
      if (continuous && liveRef.current) {
        liveRef.current = false;
        setLiveTalk(false);
      }
      setPhaseSafe("idle");
      notify(error instanceof Error ? error.message : "Unable to start speech recognition.");
    }
  }, [language, notify]);

  const startLive = useCallback(() => {
    if (!recognitionSupported) {
      setPhaseSafe("unsupported");
      notify("Live speech recognition is not supported by this browser.");
      return;
    }
    if (liveRef.current) return;
    liveRef.current = true;
    setLiveTalk(true);
    startListening(true);
  }, [recognitionSupported, notify, startListening]);

  const stopLive = useCallback(() => {
    liveRef.current = false;
    setLiveTalk(false);
    recognitionRef.current?.abort();
    recognitionRef.current = null;
    if (synthesisSupported) window.speechSynthesis.cancel();
    setInterimTranscript("");
    setPhaseSafe("idle");
  }, [synthesisSupported]);

  const startPushToTalk = useCallback(() => {
    if (liveRef.current) return;
    if (phaseRef.current === "listening") {
      recognitionRef.current?.stop();
      recognitionRef.current = null;
      setPhaseSafe("idle");
      setInterimTranscript("");
      return;
    }
    if (!recognitionSupported) {
      setPhaseSafe("unsupported");
      notify("Speech recognition is not supported by this browser.");
      return;
    }
    startListening(false);
  }, [recognitionSupported, notify, startListening]);

  const resume = useCallback(() => {
    if (liveRef.current && !recognitionRef.current && phaseRef.current !== "speaking") startListening(true);
  }, [startListening]);

  const speak = useCallback((text: string) => {
    if (!synthesisSupported) {
      notify("Text-to-speech is not available in this browser.");
      return false;
    }
    const cleanText = text.trim();
    if (!cleanText) return false;
    if (liveRef.current && recognitionRef.current) {
      setPhaseSafe("speaking");
      recognitionRef.current.stop();
      recognitionRef.current = null;
    }
    window.speechSynthesis.cancel();
    const utterance = new SpeechSynthesisUtterance(cleanText);
    const selectedVoice = voices.find((voice) => voice.name === voiceName) ??
      voices.find((voice) => voice.lang.toLowerCase() === language.toLowerCase()) ??
      voices.find((voice) => voice.lang.toLowerCase().startsWith(language.slice(0, 2).toLowerCase()));
    if (selectedVoice) utterance.voice = selectedVoice;
    utterance.lang = selectedVoice?.lang ?? language;
    utterance.rate = rate;
    utterance.onstart = () => setPhaseSafe("speaking");
    utterance.onend = () => {
      if (liveRef.current) startListening(true);
      else setPhaseSafe("idle");
    };
    utterance.onerror = () => {
      if (liveRef.current) startListening(true);
      else setPhaseSafe("idle");
    };
    window.speechSynthesis.speak(utterance);
    return true;
  }, [synthesisSupported, voices, voiceName, language, rate, notify, startListening]);

  return {
    phase, liveTalk, interimTranscript, voices, voiceName, setVoiceName, language, setLanguage, rate, setRate,
    recognitionSupported, synthesisSupported, startLive, stopLive, startPushToTalk, speak, resume,
    isLive: () => liveRef.current
  };
}


function ChatPage({ api, connected, busy, setBusy, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; busy: boolean; setBusy: (v: boolean) => void; notify: (v: string) => void }) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [conversationId, setConversationId] = useState("");
  const [draft, setDraft] = useState("");
  const [provider, setProvider] = useState("");
  const [providerName, setProviderName] = useState("Automatic model selection");
  const [history, setHistory] = useState<Array<{ id: string; title: string }>>([]);
  const [showHistory, setShowHistory] = useState(false);
  const [autoSpeak, setAutoSpeak] = useState(false);
  const submitInFlightRef = useRef(false);
  const submitMessageRef = useRef<(content: string, fromLiveTalk: boolean) => Promise<void>>(async () => undefined);
  const voice = useVoiceControls((text, live) => {
    if (live) {
      void submitMessageRef.current(text, true);
    } else {
      setDraft((current) => current.trim() ? current.trimEnd() + " " + text : text);
      notify("Voice captured. Review the transcript and press send.");
    }
  }, notify);

  useEffect(() => {
    setAutoSpeak(window.localStorage.getItem("kaal-auto-speak") === "true");
  }, []);
  useEffect(() => {
    window.localStorage.setItem("kaal-auto-speak", String(autoSpeak));
  }, [autoSpeak]);

  const submitMessage = async (rawContent: string, fromLiveTalk = false) => {
    const content = rawContent.trim();
    if (!content || !connected || busy || submitInFlightRef.current) return;
    submitInFlightRef.current = true;
    setDraft("");
    setMessages((current) => [...current, { role: "user", content }]);
    setBusy(true);
    let assistantReply = "";
    try {
      const result = await api<{ conversationId: string; message: string; provider: { id: string; name: string; model: string; fallbackUsed: boolean }; memoryContextUsed: number }>("/chat", {
        method: "POST", body: JSON.stringify({ message: content, ...(conversationId ? { conversationId } : {}), ...(provider ? { providerId: provider } : {}) })
      });
      assistantReply = result.message;
      setConversationId(result.conversationId);
      setProviderName(result.provider.name + " · " + result.provider.model + (result.provider.fallbackUsed ? " · fallback" : ""));
      setMessages((current) => [...current, { role: "assistant", content: result.message }]);
    } catch (error) {
      const message = error instanceof Error ? error.message : "Something went wrong";
      setMessages((current) => [...current, { role: "assistant", content: "I couldn't complete that response. " + message }]);
      notify(message);
    } finally {
      setBusy(false);
      submitInFlightRef.current = false;
      if (fromLiveTalk) {
        if (voice.isLive()) {
          const spoken = voice.speak(assistantReply || "I couldn't complete that request. Please try again.");
          if (!spoken) voice.resume();
        }
      } else if (autoSpeak && assistantReply) {
        voice.speak(assistantReply);
      }
    }
  };
  submitMessageRef.current = submitMessage;

  const send = async (event?: FormEvent) => {
    event?.preventDefault();
    await submitMessage(draft, false);
  };

  const loadHistory = async () => {
    try {
      const rows = await api<Array<{ id: string; title: string }>>("/conversations");
      setHistory(rows);
      setShowHistory(true);
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to load conversations"); }
  };

  const openConversation = async (id: string) => {
    try {
      voice.stopLive();
      const rows = await api<Array<{ role: string; content: string }>>("/conversations/" + id + "/messages");
      setConversationId(id);
      setMessages(rows.filter((row) => row.role === "user" || row.role === "assistant").map((row) => ({ role: row.role as "user" | "assistant", content: row.content })));
      setShowHistory(false);
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to open conversation"); }
  };

  const phaseLabel = voice.phase === "listening" ? "Listening" :
    voice.phase === "thinking" ? "Processing your words" :
    voice.phase === "speaking" ? "KAAL is speaking" :
    voice.phase === "transcribed" ? "Transcript captured" :
    voice.phase === "unsupported" ? "Voice unavailable" : "Ready when you are";

  return <div className="page-content chat-layout">
    <div className="chat-heading-row">
      <PageHeading eyebrow="YOUR ASSISTANT" title="Good evening." subtitle="What would you like to get done?" />
      <button className="soft-button" onClick={() => { voice.stopLive(); setMessages([]); setConversationId(""); setProviderName("Automatic model selection"); }}>＋ New conversation</button>
    </div>
    <div className="chat-workspace">
      <section className="chat-panel">
        {messages.length === 0 ? <div className="welcome-state">
          <div className="hero-symbol"><span>Κ</span><div className="symbol-ring ring-one" /><div className="symbol-ring ring-two" /></div>
          <div className="welcome-kicker">YOUR PERSONAL ASSISTANT</div>
          <h2>I'm here. What's<br /><em>on your mind?</em></h2>
          <p>Think out loud, give me a goal, or hand me a task.<br />We'll work it out together.</p>
          <div className="welcome-voice-actions">
            <button className="welcome-live-button" onClick={voice.liveTalk ? voice.stopLive : voice.startLive} disabled={!connected}>
              <span>{voice.liveTalk ? "Ⅱ" : "◉"}</span>{voice.liveTalk ? "End live conversation" : "Start a live conversation"}
            </button>
            <span>{voice.recognitionSupported ? "Speak naturally. KAAL will listen and reply aloud." : "Live voice input is not available in this browser."}</span>
          </div>
          <div className="suggestion-grid">
            {[
              ["Plan something", "Help me break a goal into clear steps."],
              ["Think it through", "I have a decision to make. Help me compare options."],
              ["Remember this", "Save an important preference to my long-term memory."],
              ["Explore an idea", "Help me turn an idea into a practical first version."]
            ].map(([label, text]) => <button className="suggestion-card" key={label} onClick={() => setDraft(text ?? "")}><strong>{label}</strong><span>{text}</span><b>↗</b></button>)}
          </div>
        </div> : <div className="message-list">
          {messages.map((message, index) => <div className={"message-row " + message.role} key={index + "-" + message.content.slice(0, 12)}>
            <div className="message-avatar">{message.role === "assistant" ? "Κ" : "P"}</div>
            <div className="message-content">
              <div className="message-meta"><span>{message.role === "assistant" ? "KAAL" : "YOU"}</span>{message.role === "assistant" && voice.synthesisSupported ? <button type="button" className="message-speak" onClick={() => voice.speak(message.content)} title="Read this response aloud">▶ Listen</button> : null}</div>
              <div className="message-text">{message.content}</div>
            </div>
          </div>)}
          {busy ? <div className="thinking"><span /><span /><span /> <small>KAAL is thinking</small></div> : null}
        </div>}
        <form className="composer" onSubmit={send}>
          <textarea value={draft} onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void send(); } }} placeholder={connected ? "Message KAAL…" : "Connect to KAAL to start chatting…"} disabled={!connected || busy} rows={2} />
          <div className="composer-bottom">
            <div className="composer-tools">
              <button type="button" title="Conversation history" onClick={() => void loadHistory()}>◷ <span>History</span></button>
              <button type="button" className={voice.phase === "listening" && !voice.liveTalk ? "mic-button active" : "mic-button"} title="Speak to add a transcript to the message box" onClick={voice.startPushToTalk} disabled={!connected || busy || voice.liveTalk} aria-pressed={voice.phase === "listening" && !voice.liveTalk}>◉ <span>{voice.phase === "listening" && !voice.liveTalk ? "Listening…" : "Voice input"}</span></button>
            </div>
            <div className="composer-send"><span className="provider-label">{providerName}</span><button type="submit" className="send-button" disabled={!connected || busy || !draft.trim()}>↑</button></div>
          </div>
        </form>
      </section>
      <aside className="chat-aside">
        <div className={voice.liveTalk ? "voice-card is-live" : "voice-card"}>
          <div className="voice-card-head"><div><div className="voice-eyebrow">VOICE INTERFACE</div><div className="aside-title">Talk to KAAL</div></div><span className={voice.liveTalk ? "voice-state live" : "voice-state"}>{voice.liveTalk ? "LIVE" : "READY"}</span></div>
          <div className="voice-orb-wrap"><div className={voice.phase === "listening" || voice.phase === "speaking" ? "voice-orb active" : "voice-orb"}><span>Κ</span></div></div>
          <div className="voice-phase-label">{phaseLabel}</div>
          {voice.interimTranscript ? <div className="voice-transcript">{voice.interimTranscript}</div> : null}
          <button className={voice.liveTalk ? "voice-live-toggle stop" : "voice-live-toggle"} onClick={voice.liveTalk ? voice.stopLive : voice.startLive} disabled={!connected}>
            {voice.liveTalk ? "End live talk" : "Start live talk"}
          </button>
          <div className="voice-settings">
            <label><span>Speech language</span><select value={voice.language} onChange={(e) => voice.setLanguage(e.target.value)}><option value="en-IN">English · India</option><option value="hi-IN">Hindi · India</option><option value="en-US">English · US</option><option value="en-GB">English · UK</option></select></label>
            <label><span>System voice</span><select value={voice.voiceName} onChange={(e) => voice.setVoiceName(e.target.value)}><option value="">Automatic voice</option>{voice.voices.map((item) => <option key={item.name + item.lang} value={item.name}>{item.name} · {item.lang}</option>)}</select></label>
            <label className="voice-rate-label"><span>Speaking speed <b>{voice.rate.toFixed(2)}×</b></span><input type="range" min="0.7" max="1.4" step="0.05" value={voice.rate} onChange={(e) => voice.setRate(Number(e.target.value))} /></label>
            <label className="voice-auto-toggle"><input type="checkbox" checked={autoSpeak} onChange={(e) => setAutoSpeak(e.target.checked)} /><span>Read text replies aloud automatically</span></label>
            <button type="button" className="voice-test" onClick={() => voice.speak("Hello. I'm KAAL, your personal assistant. How can I help?")} disabled={!voice.synthesisSupported}>▶ Test voice</button>
          </div>
          <p className="voice-footnote">{voice.recognitionSupported ? "Speech input uses your browser's speech service. Microphone access starts only when you activate voice." : "This browser does not expose speech recognition. Text chat and system voice playback remain available."} Replies are spoken using installed system voices.</p>
        </div>
        <div className="aside-card assistant-card"><div className="aside-card-head"><span>✳</span><i className="status-led online" /></div><div className="aside-title">KAAL is ready</div><p>Your personal intelligence, available across your workspace.</p><div className="aside-divider" /><div className="capability-row"><span>Long-term memory</span><b className="cap-on">ACTIVE</b></div><div className="capability-row"><span>Automatic model routing</span><b className="cap-on">ACTIVE</b></div><div className="capability-row"><span>Computer access</span><b className="cap-soon">PAIRING</b></div><div className="capability-row"><span>WhatsApp Business</span><b className="cap-soon">SETUP</b></div></div>
        <div className="aside-card"><div className="aside-title">A little more context.</div><p>KAAL can use the memories you save to make future conversations more relevant. You're always in control.</p><button className="text-link" onClick={() => window.dispatchEvent(new CustomEvent("kaal:navigate", { detail: "memory" }))}>Manage memory <span>↗</span></button></div>
      </aside>
    </div>
    {showHistory ? <div className="inline-drawer"><div className="drawer-head"><strong>Recent conversations</strong><button onClick={() => setShowHistory(false)}>×</button></div>{history.length ? history.map((item) => <button className="history-item" key={item.id} onClick={() => void openConversation(item.id)}>{item.title}<span>↗</span></button>) : <p className="muted">No conversations yet.</p>}</div> : null}
  </div>;
}
function TasksPage({ api, connected, busy, setBusy, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; busy: boolean; setBusy: (v: boolean) => void; notify: (v: string) => void }) {
  const [objective, setObjective] = useState("");
  const [tasks, setTasks] = useState<Task[]>([]);
  const [selected, setSelected] = useState<Task | null>(null);
  const [events, setEvents] = useState<TaskEvent[]>([]);
  const refresh = useCallback(async () => { if (!connected) return; try { setTasks(await api<Task[]>("/tasks")); } catch (error) { notify(error instanceof Error ? error.message : "Unable to load tasks"); } }, [api, connected, notify]);
  useEffect(() => { void refresh(); }, [refresh]);
  useEffect(() => {
    if (!selected?.id || !connected) return;
    let active = true;
    void Promise.all([api<Task>(`/tasks/${selected.id}`), api<TaskEvent[]>(`/tasks/${selected.id}/events`)])
      .then(([detail, timeline]) => { if (active) { setSelected(detail); setEvents(timeline); } })
      .catch(error => { if (active) notify(error instanceof Error ? error.message : "Unable to load task details"); });
    return () => { active = false; };
  }, [selected?.id, api, connected, notify]);
  const plan = async (event: FormEvent) => {
    event.preventDefault(); if (!objective.trim() || busy) return;
    setBusy(true);
    try {
      const result = await api<{ taskId: string; status: string; plan: Task["plan"] }>("/agent/plan", { method: "POST", body: JSON.stringify({ objective }) });
      setObjective(""); await refresh();
      setSelected({ id: result.taskId, objective, status: result.status, plan: result.plan });
      notify(result.status === "queued" ? "Plan queued for KAAL's execution worker." : "Plan saved. Check the approval or task details.");
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to create task plan"); }
    finally { setBusy(false); }
  };
  const act = async (action: "run" | "pause" | "cancel" | "retry") => {
    if (!selected) return;
    try {
      await api(`/tasks/${selected.id}/${action}`, { method: "POST" });
      notify(action === "run" ? "Task queued." : action === "pause" ? "Pause requested." : action === "cancel" ? "Cancellation requested." : "Safe retry queued.");
      const [detail, timeline] = await Promise.all([api<Task>(`/tasks/${selected.id}`), api<TaskEvent[]>(`/tasks/${selected.id}/events`)]);
      setSelected(detail); setEvents(timeline); await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : `Unable to ${action} task`); }
  };
  const runnable = Boolean(selected?.steps?.some(step => Boolean(step.tool_id) && ["pending", "approved"].includes(step.status)));
  return <div className="page-content">
    <PageHeading eyebrow="TASK ORCHESTRATION" title="Make it happen." subtitle="Turn an objective into a durable plan. KAAL runs only validated tools under server-side permissions." />
    <form className="task-prompt-card" onSubmit={plan}><div className="prompt-spark">✳</div><div className="task-prompt-copy"><label htmlFor="objective">What are we working on?</label><textarea id="objective" rows={3} placeholder="For example: Find my saved project preferences and summarize them…" value={objective} onChange={(e) => setObjective(e.target.value)} disabled={!connected || busy} /><div className="task-prompt-footer"><span>Built-in tools can run automatically. Sensitive writes require your approval; external and local actions remain unavailable until their connectors are implemented.</span><button className="primary-button" type="submit" disabled={!connected || busy || objective.trim().length < 5}>{busy ? "Planning…" : "Create & run plan ↗"}</button></div></div></form>
    <div className="section-title-row"><div><div className="eyebrow">YOUR WORK</div><h2>Recent tasks <span>{tasks.length}</span></h2></div><button className="soft-button" onClick={() => void refresh()}>↻ Refresh</button></div>
    <div className="task-list">{tasks.length ? tasks.map((task) => <button className="task-list-item" key={task.id} onClick={() => setSelected(task)}><span className="task-icon">◫</span><span className="task-main"><strong>{task.objective}</strong><small>{task.plan?.steps?.length ?? 0} steps · {new Date(task.created_at ?? Date.now()).toLocaleString()}</small></span><StatusPill status={task.status} /><span className="row-arrow">↗</span></button>) : <div className="empty-card"><span>◫</span><strong>No tasks yet</strong><p>Give KAAL an objective and it will turn it into a validated execution plan.</p></div>}</div>
    {selected ? <div className="detail-panel"><div className="drawer-head"><div><div className="eyebrow">TASK DETAIL</div><strong>{selected.objective}</strong></div><button onClick={() => { setSelected(null); setEvents([]); }}>×</button></div><StatusPill status={selected.status} /><p>{selected.plan?.summary}</p>
      <div className="step-list">{selected.steps?.length ? selected.steps.map((step) => <div className="step-row" key={step.id}><span className="step-number">{String(step.step_order + 1).padStart(2, "0")}</span><div><strong>{step.title}</strong><p>{step.description}</p><small>{step.environment.replaceAll("_", " ")} · {step.risk_level} risk · {step.tool_id ? `tool: ${step.tool_id}` : "manual step"} · {step.status.replaceAll("_", " ")}</small>{step.error_code ? <small className="step-error"> · {step.error_code}</small> : null}</div></div>) : selected.plan?.steps?.map((step, index) => <div className="step-row" key={`${index}-${step.title}`}><span className="step-number">{String(index + 1).padStart(2, "0")}</span><div><strong>{step.title}</strong><p>{step.description}</p><small>{step.environment.replaceAll("_", " ")} · {step.risk} risk {step.requiresApproval ? "· approval required" : ""}</small></div></div>)}</div>
      {selected.pause_reason ? <p className="notice-text">{selected.pause_reason}</p> : null}
      <div className="task-controls">{["queued", "running"].includes(selected.status) ? <><button className="soft-button" onClick={() => void act("pause")}>Pause</button><button className="danger-outline" onClick={() => void act("cancel")}>Cancel task</button></> : null}{selected.status === "paused" && runnable ? <button className="primary-button" onClick={() => void act("run")}>Resume execution ↗</button> : null}{selected.status === "failed" ? <button className="primary-button" onClick={() => void act("retry")}>Retry safe steps ↻</button> : null}{selected.status === "awaiting_approval" ? <button className="soft-button" onClick={() => window.dispatchEvent(new CustomEvent("kaal:navigate", { detail: "approvals" }))}>Review approvals ↗</button> : null}</div>
      <div className="task-timeline"><div className="eyebrow">EXECUTION HISTORY</div>{events.length ? events.map((item) => <div className="timeline-item" key={item.id}><span className="timeline-dot" /><div><strong>{item.event_type.replaceAll(".", " ")}</strong><p>{item.message}</p><small>{new Date(item.created_at).toLocaleString()}</small></div></div>) : <p className="muted">Execution events will appear here as KAAL works through the plan.</p>}</div>
    </div> : null}
  </div>;
}

function StatusPill({ status }: { status: string }) {
  const label = status.replaceAll("_", " ");
  return <span className={`status-pill status-${status}`}>{label}</span>;
}

function ApprovalsPage({ api, connected, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; notify: (v: string) => void }) {
  const [items, setItems] = useState<Approval[]>([]);
  const refresh = useCallback(async () => { if (!connected) return; try { setItems(await api<Approval[]>("/approvals")); } catch (error) { notify(error instanceof Error ? error.message : "Unable to load approvals"); } }, [api, connected, notify]);
  useEffect(() => { void refresh(); }, [refresh]);
  const decide = async (item: Approval, decision: "approved" | "rejected") => {
    try { await api(`/approvals/${item.id}/decision`, { method: "POST", body: JSON.stringify({ decision, actionHash: item.action_hash }) }); notify(decision === "approved" ? "Exact action approved. The KAAL worker can now dispatch it after connector checks." : "Action rejected."); await refresh(); }
    catch (error) { notify(error instanceof Error ? error.message : "Could not record decision"); }
  };
  return <div className="page-content"><PageHeading eyebrow="CONTROL & CONSENT" title="Your call." subtitle="Review the exact connector action and its inputs before KAAL is allowed to proceed." /><div className="notice-card"><span>◇</span><p>Approvals are bound to the exact proposed action and input. A changed proposal invalidates its approval. Approving allows the worker to attempt the registered action; the final result appears in the task history.</p></div><div className="approval-list">{items.length ? items.map((item) => <div className="approval-card" key={item.id}><div className="approval-top"><span className="risk-label">{item.risk_level} RISK</span><span className="approval-expiry">Expires {new Date(item.expires_at).toLocaleString()}</span></div><h3>{item.title}</h3><p>{item.description}</p>{item.proposed_action ? <pre>{item.proposed_action}</pre> : null}{item.tool_id ? <><div className="eyebrow">REGISTERED TOOL · {item.tool_id}</div><pre>{JSON.stringify(item.tool_input ?? {}, null, 2)}</pre></> : null}<div className="approval-actions"><button className="danger-outline" onClick={() => void decide(item, "rejected")}>Reject</button><button className="primary-button" onClick={() => void decide(item, "approved")}>Approve exact action ↗</button></div></div>) : <div className="empty-card"><span>◇</span><strong>Nothing waiting on you</strong><p>When a tool action needs your consent, it will show up here.</p></div>}</div></div>;
}

function MemoryPage({ api, connected, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; notify: (v: string) => void }) {
  const [items, setItems] = useState<Memory[]>([]);
  const [category, setCategory] = useState("profile");
  const [content, setContent] = useState("");
  const [query, setQuery] = useState("");
  const refresh = useCallback(async (q = "") => { if (!connected) return; try { setItems(await api<Memory[]>(`/memory${q ? `?q=${encodeURIComponent(q)}` : ""}`)); } catch (error) { notify(error instanceof Error ? error.message : "Unable to load memory"); } }, [api, connected, notify]);
  useEffect(() => { void refresh(); }, [refresh]);
  const save = async (event: FormEvent) => { event.preventDefault(); if (!content.trim()) return; try { await api("/memory", { method: "POST", body: JSON.stringify({ category, content, importance: 3 }) }); setContent(""); notify("Memory saved."); await refresh(query); } catch (error) { notify(error instanceof Error ? error.message : "Unable to save memory"); } };
  const remove = async (id: string) => { try { await api(`/memory/${id}`, { method: "DELETE" }); notify("Memory deleted."); await refresh(query); } catch (error) { notify(error instanceof Error ? error.message : "Unable to delete memory"); } };
  return <div className="page-content"><PageHeading eyebrow="LONG-TERM CONTEXT" title="Remember what matters." subtitle="A searchable memory you own. Inspect it, correct it, or remove it at any time." /><div className="memory-grid"><form className="memory-create" onSubmit={save}><div className="eyebrow">ADD A MEMORY</div><h3>Keep this in mind.</h3><label>Category</label><select value={category} onChange={(e) => setCategory(e.target.value)}>{["profile", "conversational", "project", "task", "knowledge", "routine", "temporary"].map((value) => <option key={value} value={value}>{value}</option>)}</select><label>What should KAAL remember?</label><textarea rows={5} value={content} onChange={(e) => setContent(e.target.value)} placeholder="A preference, important decision, project detail…" /><button className="primary-button" type="submit" disabled={!connected || !content.trim()}>Save memory ↗</button><small>Secrets, passwords, and API keys should never be stored as memories.</small></form><div className="memory-browser"><div className="memory-search"><input placeholder="Search your memories…" value={query} onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") void refresh(query); }} /><button onClick={() => void refresh(query)}>Search</button></div><div className="memory-count">{items.length} {items.length === 1 ? "memory" : "memories"}</div>{items.length ? items.map((item) => <div className="memory-item" key={item.id}><div className="memory-item-top"><span>{item.category}</span><button onClick={() => void remove(item.id)} aria-label="Delete memory">×</button></div><p>{item.content}</p><small>Importance {item.importance} · Updated {new Date(item.updatedAt).toLocaleDateString()}</small></div>) : <div className="empty-card"><span>⌘</span><strong>Your memory starts here</strong><p>Save context that will help KAAL understand what matters to you.</p></div>}</div></div></div>;
}

function IntegrationsPage({ api, connected, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; notify: (v: string) => void }) {
  type Integration = { id: string; name: string; type: string; configured: boolean; status: string; note?: string; model?: string };
  type DbProvider = { id: string; name: string; engine: "mongodb" | "postgresql"; hint: string; description: string };
  type DbConnection = { id: string; provider_id: string; name: string; engine: string; host: string; database_name: string; status: string; last_tested_at: string };
  type DbDataset = { datasetType: "table" | "collection"; schemaName: string; datasetName: string; objectType: string; granted: boolean; grantId: string | null; accessMode: string | null; columns?: Array<{ name: string; dataType: string }> };
  type DatasetPreview = { columns: Array<{ name: string; dataType: string }>; rows: Array<Record<string, unknown>>; truncated: boolean };
  type DriveFile = { id: string; name: string; mimeType: string; modifiedTime: string | null; webViewLink: string | null; size: string | null };
  const [items, setItems] = useState<Integration[]>([]);
  const [waId, setWaId] = useState("");
  const [label, setLabel] = useState("");
  const [contacts, setContacts] = useState<Array<{ id: string; wa_id: string; label?: string }>>([]);
  const [google, setGoogle] = useState<{ configured: boolean; connected: boolean; status: string; email: string | null; scopes: string[]; driveEnabled?: boolean } | null>(null);
  const [googleBusy, setGoogleBusy] = useState(false);
  const [providers, setProviders] = useState<DbProvider[]>([]);
  const [connections, setConnections] = useState<DbConnection[]>([]);
  const [databaseProvider, setDatabaseProvider] = useState("mongodb_atlas");
  const [databaseName, setDatabaseName] = useState("");
  const [connectionString, setConnectionString] = useState("");
  const [revealDatabaseUri, setRevealDatabaseUri] = useState(false);
  const [databaseBusy, setDatabaseBusy] = useState(false);
  const [exploringConnectionId, setExploringConnectionId] = useState("");
  const [datasets, setDatasets] = useState<DbDataset[]>([]);
  const [datasetsBusy, setDatasetsBusy] = useState(false);
  const [previewGrantId, setPreviewGrantId] = useState("");
  const [datasetPreview, setDatasetPreview] = useState<DatasetPreview | null>(null);
  const [datasetActionBusy, setDatasetActionBusy] = useState(false);
  const [driveQuery, setDriveQuery] = useState("");
  const [driveFiles, setDriveFiles] = useState<DriveFile[]>([]);
  const [driveBusy, setDriveBusy] = useState(false);
  const refresh = useCallback(async () => {
    if (!connected) return;
    try {
      const [integrations, registered, googleStatus, savedConnections, availableProviders] = await Promise.all([
        api<Integration[]>("/integrations"),
        api<Array<{ id: string; wa_id: string; label?: string }>>("/integrations/whatsapp/contacts"),
        api<typeof google>("/google/status"),
        api<DbConnection[]>("/connections"),
        api<DbProvider[]>("/connections/providers")
      ]);
      setItems(integrations);
      setContacts(registered);
      setGoogle(googleStatus);
      setConnections(savedConnections);
      setProviders(availableProviders);
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to load integrations"); }
  }, [api, connected, notify]);
  useEffect(() => { void refresh(); }, [refresh]);
  const addContact = async (event: FormEvent) => {
    event.preventDefault();
    try {
      await api("/integrations/whatsapp/contacts", { method: "POST", body: JSON.stringify({ waId, label }) });
      setWaId(""); setLabel(""); notify("WhatsApp contact connected."); await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to connect contact"); }
  };
  const removeContact = async (id: string) => {
    try { await api(`/integrations/whatsapp/contacts/${id}`, { method: "DELETE" }); await refresh(); }
    catch (error) { notify(error instanceof Error ? error.message : "Unable to remove contact"); }
  };
  const connectGoogle = async () => {
    setGoogleBusy(true);
    try {
      const result = await api<{ authorizationUrl: string }>("/google/connect", { method: "POST" });
      window.location.assign(result.authorizationUrl);
    } catch (error) {
      notify(error instanceof Error ? error.message : "Unable to start Google authorization");
      setGoogleBusy(false);
    }
  };
  const disconnectGoogle = async () => {
    if (!window.confirm("Disconnect Google Workspace and remove KAAL's stored Google tokens?")) return;
    setGoogleBusy(true);
    try {
      await api("/google/connection", { method: "DELETE" });
      setDriveFiles([]); notify("Google connection removed from KAAL."); await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to disconnect Google"); }
    finally { setGoogleBusy(false); }
  };
  const addDatabaseConnection = async (event: FormEvent) => {
    event.preventDefault();
    if (!databaseName.trim() || !connectionString.trim() || databaseBusy) return;
    setDatabaseBusy(true);
    try {
      await api("/connections", { method: "POST", body: JSON.stringify({
        providerId: databaseProvider, name: databaseName.trim(), connectionString: connectionString.trim()
      }) });
      setDatabaseName(""); setConnectionString(""); setRevealDatabaseUri(false);
      notify("Database connection verified and encrypted in KAAL's credential vault.");
      await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : "Could not connect this database"); }
    finally { setDatabaseBusy(false); }
  };
  const testDatabaseConnection = async (id: string) => {
    try {
      await api(`/connections/${id}/test`, { method: "POST" });
      notify("Database connection test passed."); await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : "Database connection test failed"); await refresh(); }
  };
  const removeDatabaseConnection = async (id: string) => {
    if (!window.confirm("Remove this saved database connection and its encrypted credential?")) return;
    try {
      await api(`/connections/${id}`, { method: "DELETE" });
      notify("Database connection removed."); await refresh();
    } catch (error) { notify(error instanceof Error ? error.message : "Unable to remove database connection"); }
  };
  const exploreDatabase = async (connectionId: string) => {
    setExploringConnectionId(connectionId);
    setDatasetPreview(null);
    setPreviewGrantId("");
    setDatasetsBusy(true);
    try {
      setDatasets(await api<DbDataset[]>(`/connections/${connectionId}/datasets`));
    } catch (error) {
      setDatasets([]);
      notify(error instanceof Error ? error.message : "Unable to inspect database");
    } finally { setDatasetsBusy(false); }
  };
  const grantDataset = async (dataset: DbDataset) => {
    if (!exploringConnectionId || dataset.granted || datasetActionBusy) return;
    setDatasetActionBusy(true);
    try {
      await api(`/connections/${exploringConnectionId}/datasets/grants`, {
        method: "POST",
        body: JSON.stringify({ datasetType: dataset.datasetType, schemaName: dataset.schemaName, datasetName: dataset.datasetName })
      });
      notify("Read-only access granted to this dataset.");
      await exploreDatabase(exploringConnectionId);
    } catch (error) { notify(error instanceof Error ? error.message : "Could not grant dataset access"); }
    finally { setDatasetActionBusy(false); }
  };
  const revokeDataset = async (grantId: string) => {
    if (!exploringConnectionId || datasetActionBusy) return;
    setDatasetActionBusy(true);
    try {
      await api(`/connections/${exploringConnectionId}/datasets/grants/${grantId}`, { method: "DELETE" });
      if (previewGrantId === grantId) { setPreviewGrantId(""); setDatasetPreview(null); }
      notify("Dataset access revoked.");
      await exploreDatabase(exploringConnectionId);
    } catch (error) { notify(error instanceof Error ? error.message : "Could not revoke dataset access"); }
    finally { setDatasetActionBusy(false); }
  };
  const previewDataset = async (grantId: string) => {
    if (!exploringConnectionId) return;
    setPreviewGrantId(grantId);
    setDatasetPreview(null);
    try {
      const result = await api<DatasetPreview>(`/connections/${exploringConnectionId}/datasets/grants/${grantId}/preview?limit=25`);
      setDatasetPreview(result);
    } catch (error) { notify(error instanceof Error ? error.message : "Dataset preview failed"); }
  };
  const searchDrive = async (event?: FormEvent) => {
    event?.preventDefault();
    setDriveBusy(true);
    try {
      const result = await api<{ files: DriveFile[] }>("/google/drive/files?q=" + encodeURIComponent(driveQuery.trim()) + "&pageSize=20");
      setDriveFiles(result.files);
      if (!result.files.length) notify("No matching files were visible to the KAAL Drive app connection.");
    } catch (error) { notify(error instanceof Error ? error.message : "Google Drive search failed"); }
    finally { setDriveBusy(false); }
  };
  const googleReady = Boolean(google?.configured);
  const googleConnected = Boolean(google?.connected);
  const driveEnabled = Boolean(google?.driveEnabled);
  const selectedProvider = providers.find(provider => provider.id === databaseProvider);
  return <div className="page-content">
    <PageHeading eyebrow="INTEGRATION HUB" title="Bring your world together." subtitle="Connect AI services, cloud databases, file storage, and communication tools. Each connection is scoped, visible, and revocable." />
    <div className="integration-grid">{items.map((item) => <div className="integration-card" key={item.id}><div className="integration-icon">{item.id.includes("whatsapp") ? "◉" : item.id.includes("google") ? "G" : item.type === "database" ? "▤" : "✧"}</div><div className="integration-info"><div className="integration-name">{item.name}</div><small>{item.note ?? item.model ?? (item.type === "ai_provider" ? "AI model provider" : "Service integration")}</small></div><span className={`integration-status ${item.configured ? "ready" : "pending"}`}>{item.configured ? "CONNECTED" : "SETUP"}</span></div>)}</div>

    <section className="whatsapp-setup database-setup">
      <div className="section-title-row"><div><div className="eyebrow">CLOUD DATABASES</div><h2>Connect your data stores.</h2></div><span className="integration-status ready">{providers.length} PROVIDERS</span></div>
      <p>Connect MongoDB Atlas or a managed PostgreSQL service. KAAL verifies the credentials, encrypts the connection URI, and stores only safe connection metadata in the UI.</p>
      <form className="database-form" onSubmit={addDatabaseConnection}>
        <label>Provider<select value={databaseProvider} onChange={e => setDatabaseProvider(e.target.value)}>{providers.map(provider => <option key={provider.id} value={provider.id}>{provider.name}</option>)}</select></label>
        <label>Connection name<input value={databaseName} onChange={e => setDatabaseName(e.target.value)} placeholder="e.g. Main app database" required maxLength={100} /></label>
        <label className="database-uri-field">Connection URI<div className="database-uri-control"><input type={revealDatabaseUri ? "text" : "password"} value={connectionString} onChange={e => setConnectionString(e.target.value)} placeholder={selectedProvider?.hint ?? "Paste your database connection URI"} autoComplete="off" spellCheck={false} required /><button className="uri-visibility-toggle" type="button" onClick={() => setRevealDatabaseUri(value => !value)}>{revealDatabaseUri ? "Hide" : "Show"}</button></div></label>
        <div className="database-form-foot"><small>{selectedProvider?.description ?? "The connection is verified before it is saved."} Test uses a read-only ping only.</small><button className="primary-button" type="submit" disabled={!connected || databaseBusy || !databaseName.trim() || !connectionString.trim()}>{databaseBusy ? "Verifying…" : "Verify & connect ↗"}</button></div>
      </form>
      <div className="database-connection-list">
        {connections.length ? connections.map(connection => <div className="database-connection-row" key={connection.id}>
          <div className="database-connection-icon">{connection.engine === "mongodb" ? "M" : "PG"}</div>
          <div className="database-connection-copy"><strong>{connection.name}</strong><small>{connection.host} · {connection.database_name} · {connection.engine.toUpperCase()}</small></div>
          <span className={`integration-status ${connection.status === "connected" ? "ready" : "pending"}`}>{connection.status.toUpperCase()}</span>
          <button className="soft-button" onClick={() => void exploreDatabase(connection.id)}>Explore</button><button className="soft-button" onClick={() => void testDatabaseConnection(connection.id)}>Test</button>
          <button className="danger-outline" onClick={() => void removeDatabaseConnection(connection.id)}>Remove</button>
        </div>) : <div className="empty-card compact-empty"><strong>No cloud databases connected</strong><p>Choose a provider above to securely add your first connection.</p></div>}
      </div>
      {exploringConnectionId ? <div className="database-explorer-panel">
        <div className="section-title-row">
          <div><div className="eyebrow">SCHEMA EXPLORER</div><h2>Choose exactly what KAAL can read.</h2></div>
          <button className="soft-button" onClick={() => { setExploringConnectionId(""); setDatasets([]); setDatasetPreview(null); }}>Close explorer</button>
        </div>
        <p>Browse discovered tables and collections, then grant read-only access one dataset at a time. KAAL cannot write to these sources or run custom queries.</p>
        {datasetsBusy ? <div className="empty-card compact-empty">Inspecting database schema…</div> : datasets.length ? <div className="dataset-list">
          {datasets.map(dataset => <div className="dataset-row" key={dataset.datasetType + ":" + dataset.schemaName + ":" + dataset.datasetName}>
            <div className="database-connection-icon">{dataset.datasetType === "collection" ? "M" : "T"}</div>
            <div className="database-connection-copy"><strong>{dataset.datasetName}</strong><small>{dataset.schemaName ? dataset.schemaName + " · " : ""}{dataset.objectType} · {dataset.datasetType}</small></div>
            {dataset.granted && dataset.grantId ? <><span className="integration-status ready">READ ONLY</span><button className="soft-button" onClick={() => void previewDataset(dataset.grantId!)} disabled={datasetActionBusy}>Preview</button><button className="danger-outline" onClick={() => void revokeDataset(dataset.grantId!)} disabled={datasetActionBusy}>Revoke</button></> : <button className="primary-button" onClick={() => void grantDataset(dataset)} disabled={datasetActionBusy}>Grant read access</button>}
          </div>)}
        </div> : <div className="empty-card compact-empty"><strong>No user tables or collections found</strong><p>Check the selected database and provider permissions.</p></div>}
        {datasetPreview ? <div className="dataset-preview">
          <div className="section-title-row"><div><div className="eyebrow">READ-ONLY PREVIEW</div><h2>{datasetPreview.rows.length} rows returned</h2></div>{datasetPreview.truncated ? <span className="integration-status pending">MORE ROWS AVAILABLE</span> : <span className="integration-status ready">END OF PREVIEW</span>}</div>
          <div className="dataset-table-wrap"><table className="dataset-table"><thead><tr>{datasetPreview.columns.map(column => <th key={column.name}><span>{column.name}</span><small>{column.dataType}</small></th>)}</tr></thead><tbody>{datasetPreview.rows.map((row,index) => <tr key={index}>{datasetPreview.columns.map(column => <td key={column.name}>{row[column.name] === null ? <span className="muted">NULL</span> : typeof row[column.name] === "object" ? JSON.stringify(row[column.name]) : String(row[column.name] ?? "")}</td>)}</tr>)}</tbody></table></div>
          <small className="muted">Showing a maximum of 25 rows. Preview never modifies source data.</small>
        </div> : previewGrantId ? <div className="empty-card compact-empty">Loading authorised dataset preview…</div> : null}
      </div> : null}
      <small className="muted">Available: MongoDB Atlas, Supabase, Neon, Railway, Render, Amazon RDS, Azure Database for PostgreSQL, CockroachDB, Aiven and custom PostgreSQL. Connections are not exposed as arbitrary SQL or MongoDB query tools.</small>
    </section>

    <section className="whatsapp-setup google-setup">
      <div className="eyebrow">GOOGLE WORKSPACE + DRIVE</div>
      <h2>{googleConnected ? "Your Google account is linked." : "Connect Gmail, Calendar and Drive."}</h2>
      <p>{googleConnected ? `KAAL is authorized as ${google?.email}. Gmail and Calendar access stays server-side. ` : "Authorize KAAL with your Google account. Email and calendar writes remain approval-gated."}
        Drive access is limited to files created by KAAL or explicitly opened/shared with this app. KAAL does not request full-drive indexing access.</p>
      {googleConnected ? <div className="google-connected"><span className="status-led online" /><strong>{google?.email}</strong>
        {!driveEnabled ? <button className="primary-button" onClick={() => void connectGoogle()} disabled={googleBusy}>{googleBusy ? "Opening Google…" : "Enable Google Drive ↗"}</button> : <span className="integration-status ready">DRIVE ENABLED</span>}
        <button className="danger-outline" onClick={() => void disconnectGoogle()} disabled={googleBusy}>Disconnect Google</button>
      </div> : <button className="primary-button google-connect-button" onClick={() => void connectGoogle()} disabled={!connected || !googleReady || googleBusy}>{googleBusy ? "Opening Google…" : googleReady ? "Connect Google account ↗" : "Configure Google OAuth on server"}</button>}
      <small className="muted">Google credentials and refresh tokens remain encrypted on the KAAL server. Existing Google users must reconnect once to grant the additional Drive permission.</small>
      {driveEnabled ? <div className="drive-search-panel">
        <form className="drive-search-form" onSubmit={searchDrive}><input value={driveQuery} onChange={e => setDriveQuery(e.target.value)} placeholder="Search your KAAL-accessible Drive files…" /><button className="soft-button" type="submit" disabled={driveBusy}>{driveBusy ? "Searching…" : "Search Drive"}</button></form>
        {driveFiles.length ? <div className="drive-file-list">{driveFiles.map(file => <a className="drive-file-row" key={file.id} href={file.webViewLink ?? "#"} target="_blank" rel="noreferrer"><span className="drive-file-icon">▧</span><span><strong>{file.name}</strong><small>{file.mimeType} · {file.modifiedTime ? new Date(file.modifiedTime).toLocaleDateString() : "Date unavailable"}</small></span><b>↗</b></a>)}</div> : <p className="muted">Search files that have been opened or shared with KAAL.</p>}
      </div> : null}
    </section>

    <section className="whatsapp-setup">
      <div className="eyebrow">WHATSAPP BUSINESS</div><h2>Choose who KAAL can reply to.</h2><p>Register an opted-in phone number. Inbound text messages delivered by Meta's official Cloud API are queued for the KAAL worker.</p>
      <form onSubmit={addContact}><input value={waId} onChange={e => setWaId(e.target.value)} placeholder="Phone number with country code" /><input value={label} onChange={e => setLabel(e.target.value)} placeholder="Label (optional)" /><button className="primary-button" type="submit" disabled={!connected || !waId.trim()}>Add contact</button></form>
      <div className="contact-list">{contacts.map(contact => <div className="contact-row" key={contact.id}><span>◉</span><strong>{contact.label || contact.wa_id}</strong><small>{contact.wa_id}</small><button onClick={() => void removeContact(contact.id)}>Disconnect</button></div>)}</div>
    </section>
  </div>;
}
function DevicesPage({ api, connected, notify }: { api: ReturnType<typeof useKaalApi>; connected: boolean; notify: (v: string) => void }) {
  const [devices, setDevices] = useState<Array<{ id: string; name: string; platform: string; status: string; granted_capabilities: string[]; last_seen_at: string }>>([]);
  const [pairing, setPairing] = useState<{ code: string; expiresInSeconds: number; grantedCapabilities: string[] } | null>(null);
  const [capabilities, setCapabilities] = useState(["device.status", "file.list", "file.read", "browser.navigate", "browser.extract"]);
  const refresh = useCallback(async () => { if (!connected) return; try { setDevices(await api<typeof devices>("/devices")); } catch (error) { notify(error instanceof Error ? error.message : "Unable to load devices"); } }, [api, connected, notify]);
  useEffect(() => { void refresh(); }, [refresh]);
  const startPairing = async () => { try { const result = await api<typeof pairing>("/devices/pairing", { method: "POST", body: JSON.stringify({ capabilities }) }); setPairing(result); } catch (error) { notify(error instanceof Error ? error.message : "Could not create pairing code"); } };
  const revoke = async (id: string) => { try { await api(`/devices/${id}`, { method: "DELETE" }); await refresh(); notify("Device access revoked."); } catch (error) { notify(error instanceof Error ? error.message : "Could not revoke device"); } };
  const toggle = (value: string) => setCapabilities((items) => items.includes(value) ? items.filter((item) => item !== value) : [...items, value]);
  return <div className="page-content"><PageHeading eyebrow="HYBRID EXECUTION" title="Your devices, your rules." subtitle="Pair local devices with explicit capabilities. Access can be revoked at any time." /><div className="device-layout"><div className="device-card"><div className="device-graphic">⌘</div><div className="eyebrow">PAIR A DEVICE</div><h2>Bring KAAL to your PC.</h2><p>A one-time code pairs a future KAAL companion. Pairing does not enable unrestricted computer or shell access.</p><div className="permission-options"><strong>Grant these capabilities</strong>{["device.status", "file.list", "file.read", "file.write", "browser.navigate", "browser.extract", "app.launch"].map((value) => <label key={value}><input type="checkbox" checked={capabilities.includes(value)} onChange={() => toggle(value)} />{value}</label>)}</div><button className="primary-button" onClick={() => void startPairing()} disabled={!connected}>Generate pairing code ↗</button>{pairing ? <div className="pairing-code"><span>ONE-TIME PAIRING CODE</span><strong>{pairing.code}</strong><small>Expires in 5 minutes. Share only with your own companion.</small></div> : null}</div><div className="device-list-card"><div className="section-title-row"><h2>Paired devices</h2><button className="soft-button" onClick={() => void refresh()}>↻</button></div>{devices.length ? devices.map((device) => <div className="device-row" key={device.id}><span className="device-row-icon">{device.platform === "windows" ? "▣" : "▤"}</span><div><strong>{device.name}</strong><small>{device.platform} · {device.granted_capabilities.join(", ")}</small></div><span className={`integration-status ${device.status === "online" ? "ready" : "pending"}`}>{device.status.toUpperCase()}</span><button onClick={() => void revoke(device.id)}>Revoke</button></div>) : <div className="empty-card"><span>▣</span><strong>No paired devices</strong><p>Your Windows or Android companion will appear here when paired.</p></div>}</div></div></div>;
}

function SettingsPage(props: {
  status: Status | null; connected: boolean; onReconnect: () => void;
  desktopMode: boolean; onProviderConfigured: () => void;
}) {
  const { status, connected, onReconnect, desktopMode, onProviderConfigured } = props;
  const providers = useMemo(() => status?.providers ?? [], [status]);
  const [providerId, setProviderId] = useState("groq");
  const [apiKey, setApiKey] = useState("");
  const [model, setModel] = useState("openai/gpt-oss-120b");
  const [baseUrl, setBaseUrl] = useState("");
  const [saving, setSaving] = useState(false);
  const [providerMessage, setProviderMessage] = useState("");
  const defaults: Record<string, string> = {
    groq: "openai/gpt-oss-120b",
    gemini: "gemini-3.5-flash-lite",
    nvidia: "nvidia/nemotron-3.5-super-vl-120b-a12b",
    custom: ""
  };
  const changeProvider = (value: string) => {
    setProviderId(value);
    setModel(defaults[value] ?? "");
    setProviderMessage("");
  };
  const saveProvider = async (event: FormEvent) => {
    event.preventDefault();
    if (!desktopMode || saving || !apiKey.trim() || !model.trim()) return;
    setSaving(true);
    setProviderMessage("");
    try {
      const message = await invoke<string>("configure_ai_provider", {
        providerId, apiKey: apiKey.trim(), model: model.trim(),
        baseUrl: providerId === "custom" ? baseUrl.trim() : null
      });
      setApiKey("");
      setProviderMessage(message);
      onProviderConfigured();
    } catch (error) {
      setProviderMessage(error instanceof Error ? error.message : "Could not save the model provider.");
    } finally { setSaving(false); }
  };
  return <div className="page-content">
    <PageHeading eyebrow="PREFERENCES & CONTROL" title="Make KAAL yours." subtitle="Your identity, model preferences, and privacy controls in one place." />
    <div className="settings-grid">
      <div className="settings-card">
        <div className="eyebrow">ASSISTANT IDENTITY</div>
        <div className="settings-identity"><div className="brand-mark large"><span>Κ</span><i /></div><div><h2>KAAL</h2><p>Your persistent personal assistant</p></div></div>
        <div className="settings-row"><span>Version</span><strong>0.1.0 Alpha</strong></div>
        <div className="settings-row"><span>Operating mode</span><strong>Hybrid cloud + local</strong></div>
        <div className="settings-row"><span>Model routing</span><strong>{status?.routingMode ?? "—"}</strong></div>
      </div>
      <div className="settings-card">
        <div className="eyebrow">MODEL PROVIDERS</div><h2>Intelligence, without lock-in.</h2>
        <p>Provider keys are stored in KAAL's local app data and used only by its backend. They are never sent to the KAAL web interface or written to logs.</p>
        {providers.length ? providers.map(provider => <div className="provider-row" key={provider.id}><div><strong>{provider.name}</strong><small>{provider.model}</small></div><span className={provider.configured ? "integration-status ready" : "integration-status pending"}>{provider.configured ? "CONFIGURED" : "ADD KEY"}</span></div>) : <p className="muted">No AI provider is configured yet.</p>}
        {desktopMode ? <form className="desktop-provider-form" onSubmit={saveProvider}>
          <label>Provider<select value={providerId} onChange={event => changeProvider(event.target.value)}>
            <option value="groq">Groq</option><option value="gemini">Google Gemini</option><option value="nvidia">NVIDIA NIM</option><option value="custom">Custom OpenAI-compatible</option>
          </select></label>
          {providerId === "custom" ? <label>HTTPS API base URL<input value={baseUrl} onChange={event => setBaseUrl(event.target.value)} placeholder="https://api.example.com/v1" required /></label> : null}
          <label>Model identifier<input value={model} onChange={event => setModel(event.target.value)} placeholder="Provider model ID" required maxLength={200} /></label>
          <label>Provider API key<input type="password" value={apiKey} onChange={event => setApiKey(event.target.value)} placeholder="Paste your provider key" autoComplete="off" required maxLength={2048} /></label>
          <button className="primary-button" type="submit" disabled={saving || !connected || !apiKey.trim() || !model.trim() || (providerId === "custom" && !baseUrl.trim())}>{saving ? "Saving securely…" : "Save provider & restart KAAL"}</button>
          {providerMessage ? <small className="provider-feedback" role="status">{providerMessage}</small> : null}
        </form> : <p className="muted">To change providers, use the server setup wizard. This browser session does not have permission to change server secrets.</p>}
      </div>
      <div className="settings-card wide">
        <div className="eyebrow">SECURITY MODEL</div><h2>Permission before power.</h2>
        <div className="settings-row"><span>External actions</span><strong>Approval groundwork enabled</strong></div>
        <div className="settings-row"><span>Local device access</span><strong>Device-scoped capability grants</strong></div>
        <div className="settings-row"><span>Secrets in browser</span><strong>Never exposed by provider API</strong></div>
        <div className="settings-row"><span>Session token</span><strong>{desktopMode ? "Issued by native desktop shell" : "Session-only browser storage"}</strong></div>
        <button className="soft-button" onClick={onReconnect}>{connected ? "Reconfigure API connection" : "Connect to KAAL"}</button>
      </div>
    </div>
  </div>;
}
function ConnectionModal({ initialToken, onClose, onSave }: { initialToken: string; onClose: () => void; onSave: (token: string) => void }) {
  const [value, setValue] = useState(initialToken);
  const [visible, setVisible] = useState(false);
  return <div className="modal-backdrop" role="presentation"><form className="connection-modal" onSubmit={(e) => { e.preventDefault(); onSave(value); }}><div className="modal-brand"><div className="brand-mark"><span>Κ</span><i /></div><div><strong>Connect to KAAL</strong><small>Secure your personal workspace</small></div><button type="button" onClick={onClose} aria-label="Close">×</button></div><p>Enter the workspace API token generated for your KAAL server. It stays in this browser tab session and is never sent anywhere except your configured KAAL API.</p><label>API endpoint</label><div className="api-endpoint">{API_URL}</div><label htmlFor="api-token">Workspace token</label><div className="token-input"><input id="api-token" autoFocus value={value} onChange={(e) => setValue(e.target.value)} type={visible ? "text" : "password"} placeholder="Paste KAAL_API_TOKEN" /><button type="button" onClick={() => setVisible((v) => !v)}>{visible ? "Hide" : "Show"}</button></div><button className="primary-button full" type="submit" disabled={value.trim().length < 32}>Connect workspace ↗</button><div className="modal-footnote"><span>◈</span> Use a private token. Never paste an AI provider API key here.</div></form></div>;
}

export default App;
