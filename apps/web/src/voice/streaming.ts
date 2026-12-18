export interface TranscriptChunk {
  text: string;
  final: boolean;
}

export interface TranscriptSnapshot {
  finalText: string;
  interimText: string;
}

export interface TranscriptAssembler {
  push(chunk: TranscriptChunk): TranscriptSnapshot;
  snapshot(): TranscriptSnapshot;
  reset(): TranscriptSnapshot;
  readonly empty: boolean;
}

export function normalizeTranscript(text: string): string {
  return text.replace(/\s+/g, " ").trim();
}

function appendFinal(current: string, addition: string): string {
  if (!current) return addition;
  if (current === addition || current.endsWith(` ${addition}`)) return current;
  return `${current} ${addition}`;
}

/**
 * Accumulates incremental recognition chunks into one final transcript plus the
 * latest partial. Providers may repeat or finalize the text they already sent as
 * a partial, so duplicates are dropped instead of being appended twice.
 */
export function createTranscriptAssembler(): TranscriptAssembler {
  let finalText = "";
  let interimText = "";

  const snapshot = (): TranscriptSnapshot => ({ finalText, interimText });

  return {
    push(chunk: TranscriptChunk): TranscriptSnapshot {
      const text = normalizeTranscript(chunk.text);
      if (!text) return snapshot();
      if (chunk.final) {
        if (text === interimText) interimText = "";
        finalText = appendFinal(finalText, text);
        return snapshot();
      }
      interimText = finalText === text || finalText.endsWith(` ${text}`) ? "" : text;
      return snapshot();
    },
    snapshot,
    reset(): TranscriptSnapshot {
      finalText = "";
      interimText = "";
      return snapshot();
    },
    get empty() {
      return !finalText && !interimText;
    }
  };
}

export function fullTranscript(snapshot: TranscriptSnapshot): string {
  return [snapshot.finalText, snapshot.interimText].filter(Boolean).join(" ").trim();
}
