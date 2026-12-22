import { useCallback, useEffect, useRef, useState } from 'react';
import { api, streamChat } from '../api';
import type { AgentRoleRow, Conversation, Message } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Spinner, formatTime } from '../components/ui';
import { Icon } from '../icons';
import { useDictation } from '../voice/useDictation';
import { SystemSpeaker, detectCapabilities } from '../voice/speech';

interface Pending {
  text: string;
  tools: { name: string; arguments: unknown }[];
  reasoning: string;
  error: string | null;
  model: string | null;
  provider: string | null;
  reason: string | null;
}

const EMPTY_PENDING: Pending = {
  text: '',
  tools: [],
  reasoning: '',
  error: null,
  model: null,
  provider: null,
  reason: null,
};

export function ChatView({ boot, notify, refresh }: ViewProps) {
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState('');
  const [mode, setMode] = useState(boot.settings.agentMode);
  const [model, setModel] = useState<string>(boot.settings.defaultModel ?? 'auto');
  const [agent, setAgent] = useState<string>('assistant');
  const [agents, setAgents] = useState<AgentRoleRow[]>([]);
  const [pending, setPending] = useState<Pending | null>(null);
  const [busy, setBusy] = useState(false);
  const [attachment, setAttachment] = useState<{ name: string; content: string } | null>(null);
  const abort = useRef<AbortController | null>(null);
  const speaker = useRef(new SystemSpeaker());

  const dictation = useDictation({
    deviceId: boot.settings.voice.inputDevice,
    onText: (text) => setDraft((current) => (current ? `${current} ${text}` : text)),
    onError: (message) => notify(message, 'error'),
  });

  /** Read an assistant reply aloud with the installed voices (or the cloud voice). */
  const speak = async (text: string) => {
    if (!text.trim()) return;
    const caps = await detectCapabilities();
    if (caps.synthesis) {
      await speaker.current.speak(text, {
        voiceURI: boot.settings.voice.ttsVoice,
        rate: boot.settings.voice.speechRate,
        volume: boot.settings.voice.volume,
      });
      return;
    }
    try {
      const clip = await api.post<{ mime: string; audioBase64: string }>('/live/speak', { text });
      const audio = new Audio(`data:${clip.mime};base64,${clip.audioBase64}`);
      audio.volume = boot.settings.voice.volume ?? 1;
      await audio.play();
    } catch (error) {
      notify(`Speech unavailable: ${(error as Error).message}`, 'error');
    }
  };

  useEffect(() => {
    void api
      .get<{ agents: AgentRoleRow[] }>('/agents')
      .then((data) => setAgents(data.agents))
      .catch(() => setAgents([]));
  }, []);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const fileInput = useRef<HTMLInputElement | null>(null);

  const loadConversations = useCallback(async () => {
    const data = await api.get<{ conversations: Conversation[] }>('/conversations?limit=60');
    setConversations(data.conversations);
    return data.conversations;
  }, []);

  useEffect(() => {
    void loadConversations()
      .then((list) => {
        if (list.length > 0) setActiveId(list[0].id);
      })
      .catch((error: Error) => notify(error.message, 'error'));
  }, [loadConversations, notify]);

  useEffect(() => {
    if (!activeId) {
      setMessages([]);
      return;
    }
    void api
      .get<{ messages: Message[] }>(`/conversations/${activeId}/messages`)
      .then((data) => setMessages(data.messages))
      .catch((error: Error) => notify(error.message, 'error'));
  }, [activeId, notify]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: scrollRef.current.scrollHeight, behavior: 'smooth' });
  }, [messages, pending?.text]);

  const send = async (overrideText?: string) => {
    const text = (overrideText ?? draft).trim();
    if (!text || busy) return;
    const payload = attachment
      ? `${text}\n\nAttached file: ${attachment.name}\n\`\`\`\n${attachment.content}\n\`\`\``
      : text;
    setDraft('');
    setAttachment(null);
    setBusy(true);
    setPending({ ...EMPTY_PENDING });
    setMessages((current) => [
      ...current,
      {
        id: `local-${Date.now()}`,
        conversationId: activeId ?? '',
        role: 'user',
        content: payload,
        model: null,
        status: 'complete',
        createdAt: new Date().toISOString(),
      },
    ]);
    const controller = new AbortController();
    abort.current = controller;
    let conversationId = activeId;
    try {
      await streamChat(
        {
          conversationId: activeId ?? undefined,
          text: payload,
          model: model === 'auto' ? undefined : model,
          mode,
          agent: agent === 'assistant' ? undefined : agent,
        },
        (event) => {
          switch (event.type) {
            case 'meta':
              conversationId = event.conversationId ?? conversationId;
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                model: event.model ?? null,
                provider: event.provider ?? null,
                reason: event.reason ?? null,
              }));
              break;
            case 'delta':
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                text: (current?.text ?? '') + (event.text ?? ''),
              }));
              break;
            case 'reasoning':
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                reasoning: (current?.reasoning ?? '') + (event.text ?? ''),
              }));
              break;
            case 'tool_call':
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                tools: [
                  ...(current?.tools ?? []),
                  { name: event.name ?? 'tool', arguments: event.arguments },
                ],
              }));
              break;
            case 'done':
              setPending(null);
              setMessages((current) => [
                ...current,
                {
                  id: `assistant-${Date.now()}`,
                  conversationId: conversationId ?? '',
                  role: 'assistant',
                  content: event.content ?? '',
                  model: event.model ?? null,
                  status: 'complete',
                  createdAt: new Date().toISOString(),
                },
              ]);
              if (!activeId && conversationId) setActiveId(conversationId);
              void loadConversations();
              void refresh();
              if (boot.settings.voice.autoSpeak && event.content) {
                void speak(event.content);
              }
              break;
            case 'approval':
              notify('KAAL needs approval for a tool. Raise autonomy in Agents or run in Ask mode.', 'error');
              break;
            case 'error':
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                error: event.message ?? 'Request failed',
              }));
              break;
            default:
              break;
          }
        },
        controller.signal,
      );
    } catch (error) {
      if ((error as Error).name !== 'AbortError') {
        setPending((current) => ({
          ...(current ?? EMPTY_PENDING),
          error: (error as Error).message,
        }));
      }
    } finally {
      setBusy(false);
      abort.current = null;
    }
  };

  const stop = () => {
    abort.current?.abort();
    setBusy(false);
    if (pending?.text) {
      setMessages((current) => [
        ...current,
        {
          id: `assistant-${Date.now()}`,
          conversationId: activeId ?? '',
          role: 'assistant',
          content: pending.text,
          model: pending.model,
          status: 'stopped',
          createdAt: new Date().toISOString(),
        },
      ]);
    }
    setPending(null);
  };

  const newChat = async () => {
    try {
      const data = await api.post<{ conversation: Conversation }>('/conversations', {
        title: 'New conversation',
      });
      setActiveId(data.conversation.id);
      setMessages([]);
      await loadConversations();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const remove = async (id: string) => {
    try {
      await api.delete(`/conversations/${id}`);
      const list = await loadConversations();
      if (activeId === id) setActiveId(list[0]?.id ?? null);
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const onAttach = async (file: File) => {
    if (file.size > 400_000) {
      notify('Keep attachments under 400 KB for now', 'error');
      return;
    }
    const content = await file.text();
    setAttachment({ name: file.name, content });
  };

  return (
    <div className="chat-layout">
      <aside className="chat-rail">
        <button className="btn primary" onClick={() => void newChat()}>
          <Icon name="plus" size={15} /> New chat
        </button>
        <div className="list" style={{ marginTop: 6 }}>
          {conversations.map((conversation) => (
            <div
              key={conversation.id}
              className="list-row"
              style={{
                cursor: 'pointer',
                padding: '10px 11px',
                borderColor:
                  conversation.id === activeId ? 'rgba(139, 92, 246, 0.4)' : undefined,
                background:
                  conversation.id === activeId ? 'rgba(139, 92, 246, 0.1)' : undefined,
              }}
              onClick={() => setActiveId(conversation.id)}
            >
              <div className="grow">
                <div className="list-title">{conversation.title}</div>
                <div className="list-meta">{formatTime(conversation.updatedAt)}</div>
              </div>
              <button
                className="icon-btn"
                style={{ width: 26, height: 26 }}
                aria-label="Delete conversation"
                onClick={(event) => {
                  event.stopPropagation();
                  void remove(conversation.id);
                }}
              >
                <Icon name="trash" size={13} />
              </button>
            </div>
          ))}
        </div>
      </aside>

      <div className="chat-main">
        <div className="chat-scroll" ref={scrollRef}>
          {messages.length === 0 && !pending && (
            <div style={{ margin: 'auto', width: '100%', maxWidth: 620 }}>
              <Empty icon="sparkles" title="Ask KAAL to do something">
                Describe the outcome you want. In Execute mode KAAL plans, calls tools, verifies the
                result and only then reports success.
              </Empty>
            </div>
          )}

          {messages.map((message) => (
            <div key={message.id} className={`msg ${message.role}`}>
              <div className="avatar">{message.role === 'user' ? 'You' : 'K'}</div>
              <div>
                <div className="bubble">{message.content}</div>
                <div className="msg-meta">
                  {message.model && <Badge tone="violet">{message.model}</Badge>}
                  <span>{formatTime(message.createdAt)}</span>
                  {message.status !== 'complete' && <Badge tone="amber">{message.status}</Badge>}
                  <span className="msg-actions">
                    <button
                      className="icon-btn"
                      style={{ width: 24, height: 24 }}
                      aria-label="Copy message"
                      onClick={() => void navigator.clipboard.writeText(message.content)}
                    >
                      <Icon name="copy" size={12} />
                    </button>
                    {message.role === 'user' && (
                      <button
                        className="icon-btn"
                        style={{ width: 24, height: 24 }}
                        aria-label="Resend message"
                        onClick={() => void send(message.content)}
                      >
                        <Icon name="refresh" size={12} />
                      </button>
                    )}
                  </span>
                </div>
              </div>
            </div>
          ))}

          {pending && (
            <div className="msg assistant">
              <div className="avatar">K</div>
              <div style={{ minWidth: 220 }}>
                <div className="bubble">
                  {pending.reasoning && (
                    <div className="dim small" style={{ marginBottom: 8 }}>
                      {pending.reasoning}
                    </div>
                  )}
                  {pending.text ? (
                    pending.text
                  ) : pending.error ? (
                    <span style={{ color: 'var(--red)' }}>{pending.error}</span>
                  ) : (
                    <span className="typing">
                      <span />
                      <span />
                      <span />
                    </span>
                  )}
                  <div>
                    {pending.tools.map((tool, index) => (
                      <span className="tool-chip" key={`${tool.name}-${index}`}>
                        <Icon name="mcp" size={11} /> {tool.name}
                      </span>
                    ))}
                  </div>
                </div>
                <div className="msg-meta">
                  {pending.model && <Badge tone="violet">{pending.model}</Badge>}
                  {pending.provider && <Badge tone="cyan">{pending.provider}</Badge>}
                  {pending.reason && <span>{pending.reason}</span>}
                </div>
              </div>
            </div>
          )}
        </div>

        <div className="composer">
          <div className="composer-box">
            <textarea
              value={draft}
              placeholder="Ask, plan or tell KAAL what to do…  (Enter to send, Shift+Enter for a new line)"
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.shiftKey) {
                  event.preventDefault();
                  void send();
                }
              }}
            />
            {attachment && (
              <div className="row">
                <span className="chip">
                  <Icon name="upload" size={12} /> {attachment.name}
                  <button
                    className="icon-btn"
                    style={{ width: 18, height: 18 }}
                    aria-label="Remove attachment"
                    onClick={() => setAttachment(null)}
                  >
                    <Icon name="x" size={10} />
                  </button>
                </span>
              </div>
            )}
            <div className="composer-tools">
              <input
                ref={fileInput}
                type="file"
                accept=".txt,.md,.json,.csv,.log,.ts,.tsx,.rs,.py,.js,.css,.html"
                style={{ display: 'none' }}
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  if (file) void onAttach(file);
                  event.target.value = '';
                }}
              />
              <button
                className="icon-btn"
                aria-label="Attach a text file"
                onClick={() => fileInput.current?.click()}
              >
                <Icon name="upload" size={14} />
              </button>
              <button
                className={`icon-btn ${dictation.listening ? 'recording' : ''}`}
                aria-label={dictation.listening ? 'Stop dictation' : 'Dictate a message'}
                title={dictation.listening ? 'Stop dictation' : 'Dictate a message'}
                onClick={() => dictation.toggle()}
                style={
                  dictation.listening
                    ? { color: '#fda4af', background: 'rgba(248,113,113,.16)' }
                    : undefined
                }
              >
                <Icon name={dictation.listening ? 'stop' : 'live'} size={14} />
              </button>
              <select
                className="select compact"
                value={mode}
                onChange={(event) => setMode(event.target.value as typeof mode)}
                aria-label="Agent mode"
              >
                <option value="ask">Ask</option>
                <option value="plan">Plan</option>
                <option value="execute">Execute</option>
                <option value="autonomous">Autonomous</option>
              </select>
              <select
                className="select compact"
                value={agent}
                onChange={(event) => setAgent(event.target.value)}
                aria-label="Specialized agent"
              >
                <option value="assistant">Assistant</option>
                {agents.map((row) => (
                  <option key={row.id} value={row.id}>
                    {row.name}
                  </option>
                ))}
              </select>
              <select
                className="select compact"
                value={model}
                onChange={(event) => setModel(event.target.value)}
                aria-label="Model"
              >
                <option value="auto">Auto route</option>
                {boot.models
                  .filter((row) => row.enabled)
                  .map((row) => (
                    <option key={`${row.providerId}-${row.id}`} value={row.id}>
                      {row.displayName}
                    </option>
                  ))}
              </select>
              <div className="spacer" />
              {busy ? (
                <button className="btn danger" onClick={stop}>
                  <Icon name="stop" size={13} /> Stop
                </button>
              ) : (
                <button
                  className="btn primary"
                  disabled={!draft.trim()}
                  onClick={() => void send()}
                >
                  <Icon name="send" size={14} /> Send
                </button>
              )}
              {busy && <Spinner />}
            </div>
          </div>
          <div className="row" style={{ marginTop: 8 }}>
            <span className="hint">
              {boot.settings.routingMode === 'automatic'
                ? 'Automatic routing picks the best model for each request.'
                : `Routing: ${boot.settings.routingMode}.`}{' '}
              Tool calls respect your permission rules.
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
