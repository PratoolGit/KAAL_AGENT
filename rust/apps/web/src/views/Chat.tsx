import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api, streamChat } from '../api';
import type { AgentRoleRow, ApprovalRow, Conversation, Message } from '../types';
import type { ViewProps } from '../App';
import {
  Badge,
  ConfirmModal,
  Field,
  Modal,
  SearchInput,
  SkeletonRows,
  Spinner,
  formatTime,
  riskTone,
} from '../components/ui';
import { KaalOrb } from '../components/KaalOrb';
import { Markdown } from '../components/Markdown';
import { Icon } from '../icons';
import { useDictation } from '../voice/useDictation';
import { useVoicePlayback, voicePlayer, type PlaybackSnapshot } from '../voice/player';

interface Pending {
  prompt: string;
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
  prompt: '',
  text: '',
  tools: [],
  reasoning: '',
  error: null,
  model: null,
  provider: null,
  reason: null,
  approval: null,
};

interface MessageItemProps {
  message: Message;
  isLastAssistant: boolean;
  copiedId: string | null;
  playbackState: PlaybackSnapshot['state'] | null;
  playbackEngine: string | null;
  onCopy: (id: string, text: string) => void;
  onSpeak: (text: string, id: string) => void;
  onResend: (text: string) => void;
  onRetryLast: () => void;
}

const MessageItem = memo(function MessageItem({
  message,
  isLastAssistant,
  copiedId,
  playbackState,
  playbackEngine,
  onCopy,
  onSpeak,
  onResend,
  onRetryLast,
}: MessageItemProps) {
  return (
    <div className={`msg ${message.role}`}>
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
          {playbackState === 'loading' && <Badge tone="cyan">Preparing audio…</Badge>}
          {playbackState === 'speaking' && (
            <Badge tone="green">Speaking{playbackEngine ? ` · ${playbackEngine}` : ''}</Badge>
          )}
          {playbackState === 'paused' && <Badge tone="amber">Paused</Badge>}
          <span className="msg-actions">
            <button
              type="button"
              className="icon-btn"
              style={{ width: 24, height: 24 }}
              aria-label="Copy message"
              title="Copy message"
              onClick={() => onCopy(message.id, message.content)}
            >
              <Icon name={copiedId === message.id ? 'check' : 'copy'} size={12} />
            </button>
            {message.role === 'assistant' &&
              (playbackState === 'speaking' ||
              playbackState === 'paused' ||
              playbackState === 'loading' ? (
                <>
                  {playbackState !== 'loading' && (
                    <button
                      type="button"
                      className="icon-btn"
                      style={{ width: 24, height: 24 }}
                      aria-label={playbackState === 'paused' ? 'Resume speech' : 'Pause speech'}
                      title={playbackState === 'paused' ? 'Resume' : 'Pause'}
                      onClick={() =>
                        playbackState === 'paused' ? voicePlayer.resume() : voicePlayer.pause()
                      }
                    >
                      <Icon name={playbackState === 'paused' ? 'play' : 'pause'} size={12} />
                    </button>
                  )}
                  <button
                    type="button"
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
                  type="button"
                  className="icon-btn"
                  style={{ width: 24, height: 24 }}
                  aria-label="Read aloud"
                  title="Read aloud"
                  onClick={() => onSpeak(message.content, message.id)}
                >
                  <Icon name="live" size={12} />
                </button>
              ))}
            {message.role === 'user' && (
              <button
                type="button"
                className="icon-btn"
                style={{ width: 24, height: 24 }}
                aria-label="Resend message"
                title="Resend message"
                onClick={() => onResend(message.content)}
              >
                <Icon name="refresh" size={12} />
              </button>
            )}
            {isLastAssistant && (
              <button
                type="button"
                className="icon-btn"
                style={{ width: 24, height: 24 }}
                aria-label="Retry response"
                title="Retry"
                onClick={onRetryLast}
              >
                <Icon name="refresh" size={12} />
              </button>
            )}
          </span>
        </div>
      </div>
    </div>
  );
});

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
  const [loadingList, setLoadingList] = useState(true);
  const [loadingMessages, setLoadingMessages] = useState(false);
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
  const [threadsOpen, setThreadsOpen] = useState(false);
  const [showJumpBottom, setShowJumpBottom] = useState(false);
  const [renaming, setRenaming] = useState<Conversation | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const [confirmDelete, setConfirmDelete] = useState<Conversation | null>(null);
  const [deleting, setDeleting] = useState(false);

  const abort = useRef<AbortController | null>(null);
  const activeTaskId = useRef<string | null>(null);
  const playback = useVoicePlayback();
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const fileInput = useRef<HTMLInputElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const stickToBottom = useRef(true);
  const didAutoSend = useRef(false);

  const dictation = useDictation({
    deviceId: boot.settings.voice.inputDevice,
    onText: (text) => setDraft((current) => (current ? `${current} ${text}` : text)),
    onError: (message) => notify(message, 'error'),
  });

  // Auto-resize composer textarea cleanly up to 180px.
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(180, Math.max(44, el.scrollHeight))}px`;
  }, [draft]);

  /** Read an assistant reply aloud through the unified player (backend WAV + browser fallback). */
  const speak = useCallback(
    async (text: string, messageId?: string) => {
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
    },
    [
      boot.settings.voice.speechRate,
      boot.settings.voice.ttsProvider,
      boot.settings.voice.ttsVoice,
      boot.settings.voice.volume,
      notify,
    ],
  );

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
      .catch((error: Error) => notify(error.message, 'error'))
      .finally(() => setLoadingList(false));
    // Intentionally consume navigation intent on mount.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!activeId) {
      setMessages([]);
      setLoadingMessages(false);
      return;
    }
    let cancelled = false;
    setLoadingMessages(true);
    void api
      .get<{ messages: Message[] }>(`/conversations/${activeId}/messages`)
      .then((data) => {
        if (!cancelled) {
          setMessages(data.messages);
          stickToBottom.current = true;
        }
      })
      .catch((error: Error) => {
        if (!cancelled) notify(error.message, 'error');
      })
      .finally(() => {
        if (!cancelled) setLoadingMessages(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activeId, notify]);

  // Smart auto-scroll: only follow new tokens when the user is near the bottom.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !stickToBottom.current) return;
    el.scrollTo({ top: el.scrollHeight, behavior: pending ? 'auto' : 'smooth' });
  }, [messages, pending]);

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    const nearBottom = distance < 120;
    stickToBottom.current = nearBottom;
    setShowJumpBottom(!nearBottom && (messages.length > 0 || Boolean(pending)));
  };

  const jumpToBottom = () => {
    const el = scrollRef.current;
    if (!el) return;
    stickToBottom.current = true;
    setShowJumpBottom(false);
    el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
  };

  const visibleConversations = useMemo(() => {
    const q = convSearch.trim().toLowerCase();
    const list = q
      ? conversations.filter((c) => c.title.toLowerCase().includes(q))
      : conversations;
    return [...list].sort((a, b) => Number(b.pinned) - Number(a.pinned));
  }, [conversations, convSearch]);

  const send = useCallback(
    async (overrideText?: string) => {
      const text = (overrideText ?? draft).trim();
      if (!text || busy) return;
      const includeAttachment = !overrideText && attachment;
      const payload = includeAttachment
        ? `${text}\n\nAttached file: ${attachment.name}\n\`\`\`\n${attachment.content}\n\`\`\``
        : text;
      setDraft('');
      if (includeAttachment) setAttachment(null);
      setBusy(true);
      stickToBottom.current = true;
      setPending({ ...EMPTY_PENDING, prompt: payload });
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
      activeTaskId.current = null;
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
            if (event.taskId) {
              activeTaskId.current = event.taskId;
            }
            switch (event.type) {
              case 'meta':
                conversationId = event.conversationId ?? conversationId;
                setPending((current) => ({
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
                  model: event.model ?? null,
                  provider: event.provider ?? null,
                  reason: event.reason ?? null,
                }));
                break;
              case 'delta':
                setPending((current) => ({
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
                  text: (current?.text ?? '') + (event.text ?? ''),
                }));
                break;
              case 'reasoning':
                setPending((current) => ({
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
                  reasoning: (current?.reasoning ?? '') + (event.text ?? ''),
                }));
                break;
              case 'tool_call':
                setPending((current) => ({
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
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
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
                  approval: event.approval ?? null,
                }));
                notify('Action paused — review and approve or deny below.', 'error');
                void refresh();
                break;
              }
              case 'error':
                setPending((current) => ({
                  ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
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
            ...(current ?? { ...EMPTY_PENDING, prompt: payload }),
            error: (error as Error).message,
          }));
        }
      } finally {
        setBusy(false);
        abort.current = null;
        activeTaskId.current = null;
      }
    },
    [activeId, agent, attachment, boot.settings.voice.autoSpeak, busy, draft, loadConversations, mode, model, notify, refresh, speak],
  );

  const stop = () => {
    abort.current?.abort();
    const taskId = activeTaskId.current;
    activeTaskId.current = null;
    if (taskId) {
      void api.post(`/tasks/${taskId}/cancel`).catch(() => undefined);
    } else {
      void api.post('/stop').catch(() => undefined);
    }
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
      setThreadsOpen(false);
      await loadConversations();
      textareaRef.current?.focus();
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const togglePin = async (conversation: Conversation) => {
    try {
      await api.patch(`/conversations/${conversation.id}`, { pinned: !conversation.pinned });
      await loadConversations();
      notify(conversation.pinned ? 'Thread unpinned' : 'Thread pinned');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const submitRename = async () => {
    if (!renaming || !renameValue.trim()) return;
    try {
      await api.patch(`/conversations/${renaming.id}`, { title: renameValue.trim() });
      setRenaming(null);
      await loadConversations();
      notify('Conversation renamed');
    } catch (error) {
      notify((error as Error).message, 'error');
    }
  };

  const removeConfirmed = async () => {
    if (!confirmDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/conversations/${confirmDelete.id}`);
      const list = await loadConversations();
      if (activeId === confirmDelete.id) setActiveId(list[0]?.id ?? null);
      setConfirmDelete(null);
      notify('Conversation deleted');
    } catch (error) {
      notify((error as Error).message, 'error');
    } finally {
      setDeleting(false);
    }
  };

  const copyMessage = useCallback(
    async (id: string, text: string) => {
      try {
        await navigator.clipboard.writeText(text);
        setCopiedId(id);
        window.setTimeout(() => setCopiedId((cur) => (cur === id ? null : cur)), 1500);
      } catch {
        notify('Could not access clipboard', 'error');
      }
    },
    [notify],
  );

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
    try {
      const content = await file.text();
      setAttachment({ name: file.name, content });
    } catch {
      notify(`Could not read "${file.name}". Please choose a plain text file.`, 'error');
    }
  };

  const lastUserPrompt = useMemo(
    () => [...messages].reverse().find((m) => m.role === 'user')?.content,
    [messages],
  );
  const handleRetryLast = useCallback(() => {
    if (lastUserPrompt) void send(lastUserPrompt);
  }, [lastUserPrompt, send]);
  const handleResend = useCallback((text: string) => void send(text), [send]);
  const handleSpeak = useCallback((text: string, id: string) => void speak(text, id), [speak]);

  const activeTitle = conversations.find((c) => c.id === activeId)?.title ?? 'New conversation';

  return (
    <div className="chat-layout">
      {threadsOpen && (
        <div
          className="chat-rail-backdrop"
          role="presentation"
          onClick={() => setThreadsOpen(false)}
        />
      )}
      <aside className={`chat-rail ${threadsOpen ? 'open' : ''}`} aria-label="Conversations">
        <div className="chat-rail-mobile-head">
          <span className="panel-title">Threads</span>
          <button
            type="button"
            className="icon-btn"
            aria-label="Close threads panel"
            onClick={() => setThreadsOpen(false)}
          >
            <Icon name="x" size={15} />
          </button>
        </div>
        <button type="button" className="btn primary" onClick={() => void newChat()}>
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
          {loadingList ? (
            <div style={{ padding: '8px 6px' }}>
              <SkeletonRows count={4} />
            </div>
          ) : visibleConversations.length === 0 ? (
            <div className="hint" style={{ padding: '12px 8px' }}>
              {convSearch ? 'No matching threads.' : 'No threads yet.'}
            </div>
          ) : (
            visibleConversations.map((conversation) => (
              <div
                key={conversation.id}
                className={`chat-rail-row ${conversation.id === activeId ? 'selected' : ''}`}
              >
                <button
                  type="button"
                  className="chat-rail-select"
                  aria-current={conversation.id === activeId ? 'true' : undefined}
                  onClick={() => {
                    setActiveId(conversation.id);
                    setThreadsOpen(false);
                  }}
                >
                  <div className="list-title" style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    {conversation.pinned && (
                      <span style={{ color: 'var(--accent)', flex: 'none', display: 'inline-flex' }} aria-label="Pinned">
                        <Icon name="pin" size={11} />
                      </span>
                    )}
                    <span className="truncate">{conversation.title}</span>
                  </div>
                  <div className="list-meta">{formatTime(conversation.updatedAt)}</div>
                </button>
                <div className="chat-rail-actions">
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ width: 24, height: 24 }}
                    aria-label={conversation.pinned ? `Unpin ${conversation.title}` : `Pin ${conversation.title}`}
                    title={conversation.pinned ? 'Unpin' : 'Pin'}
                    onClick={() => void togglePin(conversation)}
                  >
                    <Icon name="pin" size={12} />
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ width: 24, height: 24 }}
                    aria-label={`Rename ${conversation.title}`}
                    title="Rename"
                    onClick={() => {
                      setRenaming(conversation);
                      setRenameValue(conversation.title);
                    }}
                  >
                    <Icon name="edit" size={12} />
                  </button>
                  <button
                    type="button"
                    className="icon-btn"
                    style={{ width: 24, height: 24 }}
                    aria-label={`Delete ${conversation.title}`}
                    title="Delete"
                    onClick={() => setConfirmDelete(conversation)}
                  >
                    <Icon name="trash" size={12} />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </aside>

      <div className="chat-main">
        <div className="chat-topbar">
          <div className="row" style={{ gap: 8, minWidth: 0 }}>
            <button
              type="button"
              className="icon-btn chat-mobile-threads-btn"
              aria-label="Open conversations list"
              onClick={() => setThreadsOpen(true)}
            >
              <Icon name="panelLeft" size={15} />
            </button>
            <Icon name="chat" size={14} />
            <span className="small truncate" style={{ fontWeight: 560, color: 'var(--text-strong)' }}>
              {activeTitle}
            </span>
            {messages.length > 0 && <Badge>{messages.length} msg</Badge>}
          </div>
          <div className="row" style={{ gap: 4 }}>
            <button
              type="button"
              className="btn small ghost chat-mobile-threads-btn"
              onClick={() => void newChat()}
              aria-label="New chat"
            >
              <Icon name="plus" size={13} />
            </button>
            {messages.length > 0 && (
              <button
                type="button"
                className="btn small ghost"
                onClick={exportMarkdown}
                aria-label="Export conversation"
              >
                <Icon name="download" size={13} /> Export
              </button>
            )}
          </div>
        </div>

        <div className="chat-scroll-wrap">
          <div className="chat-scroll" ref={scrollRef} onScroll={onScroll}>
            {loadingMessages ? (
              <div style={{ maxWidth: 760, width: '100%', margin: '0 auto' }}>
                <SkeletonRows count={5} />
              </div>
            ) : messages.length === 0 && !pending ? (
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
                      onClick={() => {
                        setDraft(card.prompt);
                        textareaRef.current?.focus();
                      }}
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
            ) : null}

            {!loadingMessages &&
              messages.map((message, index) => (
                <MessageItem
                  key={message.id}
                  message={message}
                  isLastAssistant={
                    message.role === 'assistant' &&
                    index === messages.length - 1 &&
                    Boolean(lastUserPrompt)
                  }
                  copiedId={copiedId}
                  playbackState={
                    message.role === 'assistant' && playback.activeId === message.id
                      ? playback.state
                      : null
                  }
                  playbackEngine={
                    message.role === 'assistant' && playback.activeId === message.id
                      ? playback.engine
                      : null
                  }
                  onCopy={(id, text) => void copyMessage(id, text)}
                  onSpeak={handleSpeak}
                  onResend={handleResend}
                  onRetryLast={handleRetryLast}
                />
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
                      <div className="banner error" role="alert">
                        <Icon name="alert" size={15} />
                        <div className="stack grow" style={{ gap: 8 }}>
                          <span>{pending.error}</span>
                          <div className="row" style={{ gap: 6, flexWrap: 'wrap' }}>
                            {pending.prompt && (
                              <>
                                <button
                                  type="button"
                                  className="btn small"
                                  onClick={() => void send(pending.prompt)}
                                >
                                  <Icon name="refresh" size={12} /> Retry
                                </button>
                                <button
                                  type="button"
                                  className="btn small ghost"
                                  onClick={() => {
                                    setDraft(pending.prompt);
                                    setPending(null);
                                    textareaRef.current?.focus();
                                  }}
                                >
                                  Restore to composer
                                </button>
                              </>
                            )}
                            <button
                              type="button"
                              className="btn small ghost"
                              onClick={() => setPending(null)}
                            >
                              Dismiss
                            </button>
                          </div>
                        </div>
                      </div>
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
                        {pending.approval.actionHash && (
                          <span
                            className="approval-hash"
                            title={`Action hash: ${pending.approval.actionHash}`}
                          >
                            hash: {pending.approval.actionHash.slice(0, 12)}…
                          </span>
                        )}
                        <pre className="approval-card-args mono">
                          {JSON.stringify(pending.approval.arguments, null, 2)}
                        </pre>
                        <div className="row end" style={{ gap: 6 }}>
                          <button
                            type="button"
                            className="btn small"
                            onClick={async () => {
                              await decideApproval(
                                pending.approval!.id,
                                'deny',
                                pending.approval!.actionHash,
                              );
                              setPending(null);
                            }}
                          >
                            Deny
                          </button>
                          <button
                            type="button"
                            className="btn primary small"
                            onClick={async () => {
                              await decideApproval(
                                pending.approval!.id,
                                'approve',
                                pending.approval!.actionHash,
                              );
                              setPending(null);
                            }}
                          >
                            Approve
                          </button>
                        </div>
                      </div>
                    ) : (
                      <span className="typing" aria-label="KAAL is thinking">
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

          {showJumpBottom && (
            <button
              type="button"
              className="btn small jump-bottom-btn"
              onClick={jumpToBottom}
              aria-label="Scroll to latest message"
            >
              <Icon name="arrowDown" size={12} /> Latest
            </button>
          )}
        </div>

        <div className="composer">
          <div className="composer-box">
            <textarea
              ref={textareaRef}
              value={draft}
              placeholder="Ask, plan or tell KAAL what to do…  (Enter to send, Shift+Enter for a new line)"
              aria-label="Message KAAL"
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
                    type="button"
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
                type="button"
                className="icon-btn"
                aria-label="Attach a text file"
                title="Attach file"
                onClick={() => fileInput.current?.click()}
              >
                <Icon name="paperclip" size={14} />
              </button>
              <button
                type="button"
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
                <button type="button" className="btn danger" onClick={stop}>
                  <Icon name="stop" size={13} /> Stop
                </button>
              ) : (
                <button
                  type="button"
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

      {renaming && (
        <Modal
          title="Rename conversation"
          onClose={() => setRenaming(null)}
        >
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              void submitRename();
            }}
          >
            <Field label="Title" error={!renameValue.trim() ? 'Title cannot be empty.' : null}>
              <input
                className="input"
                data-autofocus
                value={renameValue}
                maxLength={120}
                aria-invalid={!renameValue.trim()}
                onChange={(event) => setRenameValue(event.target.value)}
              />
            </Field>
            <div className="row end" style={{ gap: 8 }}>
              <button type="button" className="btn" onClick={() => setRenaming(null)}>
                Cancel
              </button>
              <button type="submit" className="btn primary" disabled={!renameValue.trim()}>
                Save
              </button>
            </div>
          </form>
        </Modal>
      )}

      {confirmDelete && (
        <ConfirmModal
          title="Delete conversation?"
          message={`Permanently delete “${confirmDelete.title}” and all of its messages? This cannot be undone.`}
          confirmLabel="Delete"
          danger
          busy={deleting}
          onConfirm={removeConfirmed}
          onClose={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
