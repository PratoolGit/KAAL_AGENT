import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, streamChat } from '../api';
import type { AgentRoleRow, ApprovalRow, Conversation, Message } from '../types';
import type { ViewProps } from '../App';
import { Badge, SearchInput, Spinner, formatTime, riskTone } from '../components/ui';
import { KaalOrb } from '../components/KaalOrb';
import { Markdown } from '../components/Markdown';
import { Icon } from '../icons';
import { useDictation } from '../voice/useDictation';
import { useVoicePlayback, voicePlayer } from '../voice/player';

interface Pending {
  text: string;
  tools: { name: string; arguments: unknown }[];
  reasoning: string;
  error: string | null;
  model: string | null;
  provider: string | null;
  reason: string | null;
  approval: ApprovalRow | null;
}

const EMPTY_PENDING: Pending = {
  text: '',
  tools: [],
  reasoning: '',
  error: null,
  model: null,
  provider: null,
  reason: null,
  approval: null,
};

export function ChatView({
  boot,
  notify,
  refresh,
  decideApproval,
  initialConversationId,
  initialChatPrompt,
  initialChatMode,
  initialAutoSend,
  clearChatIntent,
}: ViewProps) {
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [convSearch, setConvSearch] = useState('');
  const [activeId, setActiveId] = useState<string | null>(initialConversationId);
  const [messages, setMessages] = useState<Message[]>([]);
  const [draft, setDraft] = useState(initialAutoSend ? '' : (initialChatPrompt ?? ''));
  const [mode, setMode] = useState(initialChatMode ?? boot.settings.agentMode);
  const [model, setModel] = useState<string>(boot.settings.defaultModel ?? 'auto');
  const [agent, setAgent] = useState<string>('assistant');
  const [agents, setAgents] = useState<AgentRoleRow[]>([]);
  const [pending, setPending] = useState<Pending | null>(null);
  const [busy, setBusy] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [attachment, setAttachment] = useState<{ name: string; content: string } | null>(null);
  const abort = useRef<AbortController | null>(null);
  const playback = useVoicePlayback();
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const fileInput = useRef<HTMLInputElement | null>(null);
  const didAutoSend = useRef(false);

  const dictation = useDictation({
    deviceId: boot.settings.voice.inputDevice,
    onText: (text) => setDraft((current) => (current ? `${current} ${text}` : text)),
    onError: (message) => notify(message, 'error'),
  });

  /** Read an assistant reply aloud through the unified player (backend WAV + browser fallback). */
  const speak = async (text: string, messageId?: string) => {
    if (!text.trim()) return;
    const ok = await voicePlayer.speak(text, {
      id: messageId,
      ttsProvider: boot.settings.voice.ttsProvider,
      voiceURI: boot.settings.voice.ttsVoice,
      rate: boot.settings.voice.speechRate,
      volume: boot.settings.voice.volume,
    });
    if (!ok) {
      const snap = voicePlayer.getSnapshot();
      if (snap.error) notify(snap.error, 'error');
    }
  };

  useEffect(() => {
    void api
      .get<{ agents: AgentRoleRow[] }>('/agents')
      .then((data) => setAgents(data.agents))
      .catch(() => setAgents([]));
  }, []);

  const loadConversations = useCallback(async () => {
    const data = await api.get<{ conversations: Conversation[] }>('/conversations?limit=80');
    setConversations(data.conversations);
    return data.conversations;
  }, []);

  useEffect(() => {
    void loadConversations()
      .then((list) => {
        if (initialConversationId) {
          setActiveId(initialConversationId);
          clearChatIntent();
        } else if (initialChatPrompt !== null) {
          setActiveId(null);
          setMessages([]);
          if (initialAutoSend && initialChatPrompt.trim() && !didAutoSend.current) {
            didAutoSend.current = true;
            const textToSend = initialChatPrompt.trim();
            clearChatIntent();
            void send(textToSend);
          } else {
            setDraft(initialChatPrompt);
            clearChatIntent();
          }
        } else if (!activeId && list.length > 0) {
          setActiveId(list[0]!.id);
        }
      })
      .catch((error: Error) => notify(error.message, 'error'));
    // Intentionally consume navigation intent on mount.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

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

  const visibleConversations = useMemo(() => {
    const q = convSearch.trim().toLowerCase();
    if (!q) return conversations;
    return conversations.filter((c) => c.title.toLowerCase().includes(q));
  }, [conversations, convSearch]);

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
            case 'approval': {
              setPending((current) => ({
                ...(current ?? EMPTY_PENDING),
                approval: event.approval ?? null,
              }));
              notify('Action paused — review and approve or deny below.', 'error');
              void refresh();
              break;
            }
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
      setPending(null);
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

  const copyMessage = async (id: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(id);
      window.setTimeout(() => setCopiedId((cur) => (cur === id ? null : cur)), 1500);
    } catch {
      notify('Could not access clipboard', 'error');
    }
  };

  const exportMarkdown = () => {
    if (messages.length === 0) return;
    const title = conversations.find((c) => c.id === activeId)?.title ?? 'kaal-conversation';
    const md = [
      `# ${title}`,
      '',
      ...messages.map((m) => `### ${m.role === 'user' ? 'You' : 'KAAL'}\n\n${m.content}\n`),
    ].join('\n');
    const blob = new Blob([md], { type: 'text/markdown;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${title.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 40) || 'chat'}.md`;
    link.click();
    URL.revokeObjectURL(url);
    notify('Conversation exported as Markdown');
  };

  const onAttach = async (file: File) => {
    if (file.size > 400_000) {
      notify('Keep attachments under 400 KB for now', 'error');
      return;
    }
    const content = await file.text();
    setAttachment({ name: file.name, content });
  };

  const lastUserPrompt = [...messages].reverse().find((m) => m.role === 'user')?.content;

  return (
    <div className="chat-layout">
      <aside className="chat-rail">
        <button className="btn primary" onClick={() => void newChat()}>
          <Icon name="plus" size={14} /> New chat
        </button>
        <div style={{ marginTop: 10 }}>
          <SearchInput
            value={convSearch}
            onChange={setConvSearch}
            placeholder="Filter threads…"
            ariaLabel="Filter conversations"
            className="full"
          />
        </div>
        <div className="chat-rail-head">
          <span>Conversations</span>
          <span>{visibleConversations.length}</span>
        </div>
        <div className="list">
          {visibleConversations.length === 0 ? (
            <div className="hint" style={{ padding: '12px 8px' }}>
              {convSearch ? 'No matching threads.' : 'No threads yet.'}
            </div>
          ) : (
            visibleConversations.map((conversation) => (
              <div
                key={conversation.id}
                className={`list-row ${conversation.id === activeId ? 'selected' : ''}`}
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
            ))
          )}
        </div>
      </aside>

      <div className="chat-main">
        {messages.length > 0 && (
          <div className="chat-topbar">
            <div className="row" style={{ gap: 8, minWidth: 0 }}>
              <Icon name="chat" size={14} />
              <span className="small truncate" style={{ fontWeight: 560, color: 'var(--text-strong)' }}>
                {conversations.find((c) => c.id === activeId)?.title ?? 'Conversation'}
              </span>
              <Badge>{messages.length} msg</Badge>
            </div>
            <button
              className="btn small ghost"
              onClick={exportMarkdown}
              aria-label="Export conversation"
            >
              <Icon name="download" size={13} /> Export
            </button>
          </div>
        )}

        <div className="chat-scroll" ref={scrollRef}>
          {messages.length === 0 && !pending && (
            <div className="chat-hero reveal">
              <KaalOrb size={62} phase="idle" />
              <div>
                <h2>What are we working on?</h2>
                <p>
                  Ask a question, plan a workflow, or switch to Execute mode so KAAL can run tools
                  and verify results — always checking before sensitive actions.
                </p>
              </div>
              <div className="starter-grid">
                {[
                  { icon: 'terminal', title: 'Inspect & debug', desc: 'Walk through code, logs, or failing tests', prompt: 'Help me debug ' },
                  { icon: 'layers', title: 'Draft a plan', desc: 'Structure an engineering or project roadmap', prompt: 'Create a detailed implementation plan for ' },
                  { icon: 'globe', title: 'Research topic', desc: 'Gather options, pros, cons, and next steps', prompt: 'Research and summarize the key trade-offs for ' },
                  { icon: 'automations', title: 'Build a workflow', desc: 'Turn a recurring chore into an automation', prompt: 'Suggest an automation workflow for ' },
                ].map((card) => (
                  <button
                    key={card.title}
                    type="button"
                    className="starter-card"
                    onClick={() => setDraft(card.prompt)}
                  >
                    <span className="starter-icon" aria-hidden="true">
                      <Icon name={card.icon} size={14} />
                    </span>
                    <span className="grow" style={{ minWidth: 0 }}>
                      <span className="starter-title" style={{ display: 'block' }}>{card.title}</span>
                      <span className="starter-desc" style={{ display: 'block' }}>{card.desc}</span>
                    </span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {messages.map((message, index) => (
            <div key={message.id} className={`msg ${message.role}`}>
              <div className="avatar">
                {message.role === 'user' ? (
                  'You'
                ) : (
                  <img src="/kaal-icon.png" alt="KAAL" className="avatar-img" />
                )}
              </div>
              <div style={{ minWidth: 0, maxWidth: 'min(760px, 100%)' }}>
                {message.role === 'assistant' && (
                  <div className="msg-role-line">
                    <span>KAAL</span>
                    {message.model && <Badge tone="violet">{message.model}</Badge>}
                  </div>
                )}
                <div className="bubble">
                  {message.role === 'assistant' ? (
                    <Markdown content={message.content} />
                  ) : (
                    message.content
                  )}
                </div>
                <div className="msg-meta">
                  <span>{formatTime(message.createdAt)}</span>
                  {message.status !== 'complete' && <Badge tone="amber">{message.status}</Badge>}
                  {message.role === 'assistant' && playback.activeId === message.id && playback.state === 'loading' && (
                    <Badge tone="cyan">Preparing audio…</Badge>
                  )}
                  {message.role === 'assistant' && playback.activeId === message.id && playback.state === 'speaking' && (
                    <Badge tone="green">Speaking{playback.engine ? ` · ${playback.engine}` : ''}</Badge>
                  )}
                  {message.role === 'assistant' && playback.activeId === message.id && playback.state === 'paused' && (
                    <Badge tone="amber">Paused</Badge>
                  )}
                  <span className="msg-actions">
                    <button
                      className="icon-btn"
                      style={{ width: 24, height: 24 }}
                      aria-label="Copy message"
                      onClick={() => void copyMessage(message.id, message.content)}
                    >
                      <Icon name={copiedId === message.id ? 'check' : 'copy'} size={12} />
                    </button>
                    {message.role === 'assistant' &&
                      (playback.activeId === message.id &&
                      (playback.state === 'speaking' || playback.state === 'paused' || playback.state === 'loading') ? (
                        <>
                          {playback.state !== 'loading' && (
                            <button
                              className="icon-btn"
                              style={{ width: 24, height: 24 }}
                              aria-label={playback.state === 'paused' ? 'Resume speech' : 'Pause speech'}
                              title={playback.state === 'paused' ? 'Resume' : 'Pause'}
                              onClick={() =>
                                playback.state === 'paused'
                                  ? voicePlayer.resume()
                                  : voicePlayer.pause()
                              }
                            >
                              <Icon name={playback.state === 'paused' ? 'play' : 'clock'} size={12} />
                            </button>
                          )}
                          <button
                            className="icon-btn"
                            style={{ width: 24, height: 24 }}
                            aria-label="Stop speech"
                            title="Stop"
                            onClick={() => voicePlayer.stop()}
                          >
                            <Icon name="stop" size={12} />
                          </button>
                        </>
                      ) : (
                        <button
                          className="icon-btn"
                          style={{ width: 24, height: 24 }}
                          aria-label="Read aloud"
                          title="Read aloud"
                          onClick={() => void speak(message.content, message.id)}
                        >
                          <Icon name="live" size={12} />
                        </button>
                      ))}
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
                    {message.role === 'assistant' && index === messages.length - 1 && lastUserPrompt && (
                      <button
                        className="icon-btn"
                        style={{ width: 24, height: 24 }}
                        aria-label="Retry response"
                        title="Retry"
                        onClick={() => void send(lastUserPrompt)}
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
              <div className="avatar">
                <img src="/kaal-icon.png" alt="KAAL" className="avatar-img" />
              </div>
              <div style={{ minWidth: 220, maxWidth: 'min(760px, 100%)' }}>
                <div className="bubble">
                  {pending.reasoning && (
                    <details className="reasoning-disclosure">
                      <summary>Thinking…</summary>
                      <div style={{ marginTop: 6 }}>{pending.reasoning}</div>
                    </details>
                  )}
                  {pending.text ? (
                    <Markdown content={pending.text} />
                  ) : pending.error ? (
                    <span style={{ color: 'var(--red)' }}>{pending.error}</span>
                  ) : pending.approval ? (
                    <div className="approval-card">
                      <div className="row between" style={{ gap: 8 }}>
                        <span className="approval-card-title">
                          Approval required: {pending.approval.tool}
                        </span>
                        <Badge tone={riskTone(pending.approval.risk)}>
                          {pending.approval.risk}
                        </Badge>
                      </div>
                      <div className="small muted">{pending.approval.summary}</div>
                      <pre className="approval-card-args mono">
                        {JSON.stringify(pending.approval.arguments, null, 2)}
                      </pre>
                      <div className="row end" style={{ gap: 6 }}>
                        <button
                          className="btn small"
                          onClick={async () => {
                            await decideApproval(pending.approval!.id, 'deny');
                            setPending(null);
                          }}
                        >
                          Deny
                        </button>
                        <button
                          className="btn primary small"
                          onClick={async () => {
                            await decideApproval(pending.approval!.id, 'approve');
                            setPending(null);
                          }}
                        >
                          Approve
                        </button>
                      </div>
                    </div>
                  ) : (
                    <span className="typing">
                      <span />
                      <span />
                      <span />
                    </span>
                  )}
                  {pending.tools.length > 0 && (
                    <div style={{ marginTop: 8 }}>
                      {pending.tools.map((tool, index) => (
                        <span className="tool-chip live" key={`${tool.name}-${index}`}>
                          <span className="pulse-dot" style={{ width: 5, height: 5 }} />
                          <Icon name="mcp" size={11} /> {tool.name}
                        </span>
                      ))}
                    </div>
                  )}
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
                title="Attach file"
                onClick={() => fileInput.current?.click()}
              >
                <Icon name="paperclip" size={14} />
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
          <div className="composer-meta-row">
            <span className="hint">
              {boot.settings.routingMode === 'automatic'
                ? 'Automatic routing picks the best model for each request.'
                : `Routing: ${boot.settings.routingMode}.`}{' '}
              Tool calls respect your permission rules.
            </span>
            <span className="hint" style={{ whiteSpace: 'nowrap' }}>
              <kbd className="kbd">↵</kbd> send · <kbd className="kbd">⇧↵</kbd> line
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
