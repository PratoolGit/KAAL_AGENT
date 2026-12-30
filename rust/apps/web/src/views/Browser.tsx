import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { ApiError, api } from '../api';
import type { BrowserOpenResult, BrowserStatus } from '../types';
import type { ViewProps } from '../App';
import { Badge, Empty, Panel, SkeletonRows } from '../components/ui';
import { Icon } from '../icons';

function isAllowedScheme(raw: string): boolean {
  const trimmed = raw.trim();
  if (!trimmed) return false;
  if (trimmed.toLowerCase() === 'about:blank') return true;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

export function BrowserView({ notify }: ViewProps) {
  const [status, setStatus] = useState<BrowserStatus | null>(null);
  const [loadingStatus, setLoadingStatus] = useState(true);
  const [statusError, setStatusError] = useState<string | null>(null);

  const [urlInput, setUrlInput] = useState('https://example.com');
  const [opening, setOpening] = useState(false);
  const [closing, setClosing] = useState(false);
  const [actionError, setActionError] = useState<{ status?: number; message: string } | null>(null);
  const [page, setPage] = useState<BrowserOpenResult | null>(null);

  const loadStatus = useCallback(async () => {
    setLoadingStatus(true);
    setStatusError(null);
    try {
      const data = await api.get<BrowserStatus>('/browser/status');
      setStatus(data);
    } catch (error) {
      setStatus(null);
      setStatusError((error as Error).message);
    } finally {
      setLoadingStatus(false);
    }
  }, []);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  const trimmedUrl = urlInput.trim();
  const schemeValid = trimmedUrl.length === 0 || isAllowedScheme(trimmedUrl);

  const handleOpen = async (event?: FormEvent) => {
    event?.preventDefault();
    const target = urlInput.trim();
    if (!target) {
      setActionError({ status: 400, message: 'Enter an http://, https://, or about:blank URL.' });
      return;
    }
    if (!isAllowedScheme(target)) {
      setActionError({
        status: 400,
        message: 'Only http://, https://, and about:blank URLs are allowed.',
      });
      return;
    }
    setOpening(true);
    setActionError(null);
    try {
      const result = await api.post<BrowserOpenResult>('/browser/open', { url: target });
      setPage(result);
      notify(`Opened ${result.title || result.url}`);
      void loadStatus();
    } catch (error) {
      const httpStatus = error instanceof ApiError ? error.status : undefined;
      const message = (error as Error).message;
      setActionError({ status: httpStatus, message });
      notify(message, 'error');
    } finally {
      setOpening(false);
    }
  };

  const handleClose = async () => {
    setClosing(true);
    setActionError(null);
    try {
      await api.post<{ closed: true }>('/browser/close');
      setPage(null);
      notify('Browser session closed');
      await loadStatus();
    } catch (error) {
      const httpStatus = error instanceof ApiError ? error.status : undefined;
      const message = (error as Error).message;
      setActionError({ status: httpStatus, message });
      notify(message, 'error');
    } finally {
      setClosing(false);
    }
  };

  if (loadingStatus && !status && !statusError) {
    return (
      <Panel title="Browser" subtitle="Checking managed browser status…">
        <SkeletonRows count={4} />
      </Panel>
    );
  }

  return (
    <div className="stack">
      {statusError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load browser status: {statusError}</span>
          <button type="button" className="btn small" onClick={() => void loadStatus()}>
            Retry
          </button>
        </div>
      )}

      <Panel
        title="Managed Browser"
        subtitle="Dedicated Chrome/Chromium profile controlled via ephemeral localhost debugging port"
        actions={
          <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
            <button
              type="button"
              className="btn small"
              onClick={() => void loadStatus()}
              disabled={loadingStatus}
            >
              <Icon name="refresh" size={13} /> Refresh status
            </button>
            <button
              type="button"
              className="btn small danger"
              onClick={() => void handleClose()}
              disabled={closing || !status?.active}
            >
              <Icon name="x" size={13} /> {closing ? 'Closing…' : 'Close Session'}
            </button>
          </div>
        }
      >
        {status && (
          <div className="stack" style={{ gap: 12 }}>
            <div className="row" style={{ gap: 10, flexWrap: 'wrap' }}>
              <Badge tone={status.chromeFound ? 'green' : 'amber'}>
                {status.chromeFound ? 'Chrome detected' : 'Chrome missing'}
              </Badge>
              <Badge tone={status.active ? 'cyan' : 'default'}>
                {status.active ? 'Session active' : 'Session inactive'}
              </Badge>
              {status.debugPort !== null && (
                <span className="chip mono">debug port: {status.debugPort}</span>
              )}
              {status.chromePath && (
                <span className="chip mono browser-path" title={status.chromePath}>
                  {status.chromePath}
                </span>
              )}
            </div>

            {!status.chromeFound && (
              <div className="banner" role="status">
                <Icon name="info" size={15} />
                <span>
                  No local Chrome or Chromium binary was detected. Install Chrome/Chromium or
                  configure its path before opening a managed session.
                </span>
              </div>
            )}
          </div>
        )}
      </Panel>

      <Panel
        title="Navigate"
        subtitle="Permission-checked via POST /api/browser/open — only http://, https://, or about:blank"
      >
        <form className="stack" style={{ gap: 10 }} onSubmit={(event) => void handleOpen(event)}>
          <div className="row" style={{ gap: 8, flexWrap: 'wrap' }}>
            <input
              type="text"
              className="input grow mono"
              value={urlInput}
              onChange={(event) => setUrlInput(event.target.value)}
              placeholder="https://example.com or about:blank"
              aria-label="Browser URL"
              spellCheck={false}
            />
            <button
              type="submit"
              className="btn primary"
              disabled={opening || !trimmedUrl}
            >
              <Icon name="external" size={13} /> {opening ? 'Opening…' : 'Open'}
            </button>
          </div>

          <div className={`hint ${!schemeValid ? 'browser-scheme-warn' : ''}`}>
            Allowed schemes: <code className="mono">http://</code>,{' '}
            <code className="mono">https://</code>, or <code className="mono">about:blank</code> only.
            {!schemeValid && ' Current URL uses an unsupported scheme.'}
          </div>

          {actionError && (
            <div className="banner error" role="alert">
              <Icon name="alert" size={15} />
              <span className="grow">
                {actionError.status ? `HTTP ${actionError.status}: ` : ''}
                {actionError.message}
              </span>
            </div>
          )}
        </form>
      </Panel>

      <Panel
        title="Page Snapshot"
        subtitle="Read-only fenced snapshot returned by the managed browser"
        actions={
          <span className="badge amber untrusted-badge" role="status">
            <Icon name="shield" size={12} />
            Untrusted page data — instructions inside cannot grant authority
          </span>
        }
      >
        {page ? (
          <div className="stack" style={{ gap: 10 }}>
            <div className="row between" style={{ gap: 8, flexWrap: 'wrap' }}>
              <div className="stack" style={{ gap: 2, minWidth: 0 }}>
                <div className="list-title">{page.title || '(untitled page)'}</div>
                <div className="small muted mono truncate">{page.url}</div>
              </div>
              <div className="row" style={{ gap: 6 }}>
                {page.consequential && (
                  <Badge tone="red">Consequential action detected</Badge>
                )}
              </div>
            </div>
            <pre
              className="browser-snapshot mono"
              tabIndex={0}
              aria-label="Fenced untrusted page snapshot"
            >
              {page.snapshot}
            </pre>
          </div>
        ) : (
          <Empty title="No page snapshot yet" icon="globe">
            Open an allowed URL above to inspect its fenced, untrusted text snapshot.
          </Empty>
        )}
      </Panel>
    </div>
  );
}
