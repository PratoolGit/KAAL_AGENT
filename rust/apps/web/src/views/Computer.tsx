import { useCallback, useEffect, useState } from 'react';
import { api } from '../api';
import type { ComputerScreenshot, ComputerStatus, ComputerWindow } from '../types';
import type { ViewProps } from '../App';
import {
  Badge,
  Empty,
  Panel,
  SkeletonRows,
  TableWrap,
  formatTime,
  riskTone,
} from '../components/ui';
import { Icon } from '../icons';

export function ComputerView({ notify, onEmergencyStop, stopping }: ViewProps) {
  const [status, setStatus] = useState<ComputerStatus | null>(null);
  const [windows, setWindows] = useState<ComputerWindow[]>([]);
  const [screenshot, setScreenshot] = useState<ComputerScreenshot | null>(null);
  const [loadingStatus, setLoadingStatus] = useState(true);
  const [loadingWindows, setLoadingWindows] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [statusError, setStatusError] = useState<string | null>(null);
  const [windowsError, setWindowsError] = useState<string | null>(null);
  const [screenshotError, setScreenshotError] = useState<string | null>(null);

  const loadWindows = useCallback(async () => {
    setLoadingWindows(true);
    setWindowsError(null);
    try {
      const data = await api.get<{ windows: ComputerWindow[] }>('/computer/windows');
      setWindows(data.windows ?? []);
    } catch (error) {
      setWindows([]);
      setWindowsError((error as Error).message);
    } finally {
      setLoadingWindows(false);
    }
  }, []);

  const loadStatus = useCallback(async () => {
    setLoadingStatus(true);
    setStatusError(null);
    try {
      const data = await api.get<ComputerStatus>('/computer/status');
      setStatus(data);
      if (data.available) {
        void loadWindows();
      } else {
        setWindows([]);
        setWindowsError(null);
      }
    } catch (error) {
      setStatus(null);
      setStatusError((error as Error).message);
    } finally {
      setLoadingStatus(false);
    }
  }, [loadWindows]);

  useEffect(() => {
    void loadStatus();
  }, [loadStatus]);

  const captureScreenshot = async () => {
    setCapturing(true);
    setScreenshotError(null);
    try {
      const data = await api.post<ComputerScreenshot>('/computer/screenshot');
      setScreenshot(data);
      notify(`Captured ${data.width}×${data.height} screenshot`);
    } catch (error) {
      const msg = (error as Error).message;
      setScreenshotError(msg);
      notify(msg, 'error');
    } finally {
      setCapturing(false);
    }
  };

  if (loadingStatus && !status && !statusError) {
    return (
      <Panel title="Computer Use" subtitle="Checking desktop automation backend…">
        <SkeletonRows count={4} />
      </Panel>
    );
  }

  const available = Boolean(status?.available);

  return (
    <div className="stack">
      {statusError && (
        <div className="banner error" role="alert">
          <Icon name="alert" size={15} />
          <span className="grow">Could not load computer status: {statusError}</span>
          <button type="button" className="btn small" onClick={() => void loadStatus()}>
            Retry
          </button>
        </div>
      )}

      <Panel
        title="Desktop backend"
        subtitle="Real-time status reported by the local Rust core — no simulated previews"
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
              className="btn small danger emergency-stop-btn"
              onClick={() => void onEmergencyStop()}
              disabled={stopping}
              aria-label="Emergency Stop"
            >
              <Icon name="stop" size={12} /> {stopping ? 'Stopping…' : 'Emergency Stop'}
            </button>
          </div>
        }
      >
        {status && (
          <div className="stack" style={{ gap: 12 }}>
            <div className="row" style={{ gap: 10, flexWrap: 'wrap' }}>
              <Badge tone={available ? 'green' : 'amber'}>
                {available ? status.backend : `Unavailable on ${status.platform}`}
              </Badge>
              <span className="chip mono">platform: {status.platform}</span>
              <span className="chip">{status.tools.length} computer tool{status.tools.length === 1 ? '' : 's'}</span>
            </div>

            {!available && (
              <div className="banner" role="status">
                <Icon name="info" size={15} />
                <span>
                  Computer automation is unavailable on <strong>{status.platform}</strong> (
                  {status.backend}). Live window listing and desktop screenshots require the Windows
                  UI Automation backend.
                </span>
              </div>
            )}
          </div>
        )}
      </Panel>

      <div className="grid cols-2" style={{ alignItems: 'start' }}>
        <Panel
          title="Screen capture"
          subtitle="Permission-checked via POST /api/computer/screenshot"
          actions={
            <button
              type="button"
              className="btn primary small"
              onClick={() => void captureScreenshot()}
              disabled={capturing || !available}
            >
              <Icon name="play" size={12} /> {capturing ? 'Capturing…' : 'Capture Screenshot'}
            </button>
          }
        >
          {screenshotError && (
            <div className="banner error" role="alert" style={{ marginBottom: 12 }}>
              <Icon name="alert" size={14} />
              <span>{screenshotError}</span>
            </div>
          )}

          {screenshot ? (
            <div className="stack" style={{ gap: 8 }}>
              <img
                src={screenshot.dataUrl}
                alt={`Captured desktop screenshot (${screenshot.width}×${screenshot.height})`}
                className="computer-preview"
              />
              <div className="row between small muted">
                <span className="mono">
                  {screenshot.width} × {screenshot.height} px
                </span>
                <span>{formatTime(screenshot.capturedAt)}</span>
              </div>
            </div>
          ) : (
            <Empty title={available ? 'No screenshot captured yet' : 'Screen capture unavailable'} icon="terminal">
              {available
                ? 'Click Capture Screenshot to request a permission-checked frame from Windows.'
                : `Unavailable on ${status?.platform ?? 'this platform'}. No fake preview is rendered.`}
            </Empty>
          )}
        </Panel>

        <Panel
          title="Computer tools"
          subtitle="Registered tools in the computer category and their approval requirement"
          tight
        >
          {!status || status.tools.length === 0 ? (
            <Empty title="No computer tools registered" icon="terminal">
              Tools exposed by the core computer backend will appear here.
            </Empty>
          ) : (
            <TableWrap label="Computer tools">
              <table className="table">
                <thead>
                  <tr>
                    <th scope="col">Tool</th>
                    <th scope="col">Risk</th>
                    <th scope="col">Approval</th>
                  </tr>
                </thead>
                <tbody>
                  {status.tools.map((tool) => (
                    <tr key={tool.name}>
                      <td className="mono">{tool.name}</td>
                      <td>
                        <Badge tone={riskTone(tool.risk)}>{tool.risk}</Badge>
                      </td>
                      <td>
                        <Badge tone={tool.requiresApproval ? 'amber' : 'green'}>
                          {tool.requiresApproval ? 'required' : 'automatic'}
                        </Badge>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </TableWrap>
          )}
        </Panel>
      </div>

      <Panel
        title="Open windows"
        subtitle="Queried from GET /api/computer/windows"
        actions={
          <button
            type="button"
            className="btn small"
            onClick={() => void loadWindows()}
            disabled={loadingWindows || !available}
          >
            <Icon name="refresh" size={13} /> {loadingWindows ? 'Refreshing…' : 'Refresh Windows'}
          </button>
        }
        tight
      >
        {windowsError && (
          <div className="banner error" role="alert" style={{ margin: '12px 16px' }}>
            <Icon name="alert" size={14} />
            <span className="grow">{windowsError}</span>
            <button type="button" className="btn small" onClick={() => void loadWindows()}>
              Retry
            </button>
          </div>
        )}

        {!available ? (
          <Empty title={`Unavailable on ${status?.platform ?? 'this platform'}`} icon="layers">
            Window enumeration requires a supported desktop automation backend.
          </Empty>
        ) : loadingWindows && windows.length === 0 ? (
          <div style={{ padding: 16 }}>
            <SkeletonRows count={4} />
          </div>
        ) : windows.length === 0 ? (
          <Empty title="No windows reported" icon="layers">
            Click Refresh Windows to query open desktop windows from the backend.
          </Empty>
        ) : (
          <TableWrap label="Open windows">
            <table className="table">
              <thead>
                <tr>
                  <th scope="col">Title</th>
                  <th scope="col">Class</th>
                  <th scope="col">PID</th>
                  <th scope="col">Visible</th>
                </tr>
              </thead>
              <tbody>
                {windows.map((win) => (
                  <tr key={win.handle}>
                    <td>{win.title || <span className="dim">(untitled)</span>}</td>
                    <td className="mono">{win.className}</td>
                    <td className="mono">{win.processId}</td>
                    <td>
                      <Badge tone={win.visible ? 'green' : 'default'}>
                        {win.visible ? 'visible' : 'hidden'}
                      </Badge>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </TableWrap>
        )}
      </Panel>
    </div>
  );
}
