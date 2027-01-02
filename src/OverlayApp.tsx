import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "./api";
import { CheckIcon, CloseIcon, WaveIcon } from "./components/Icons";
import type { OverlaySnapshot } from "./types";

const INITIAL_SNAPSHOT: OverlaySnapshot = {
  phase: "IDLE",
  isEditMode: false,
  selectedChars: 0,
  isLive: false,
  handsFree: false,
  level: 0,
  previewFinal: "",
  previewInterim: "",
  statusMessage: "",
  targetApp: null,
  liveFontSize: 15,
  liveBoxWidth: 640,
  liveBoxHeight: 156,
  maxOverlayWidth: 920,
};

const BAR_WEIGHTS = [0.45, 0.78, 1.0, 0.72, 0.42];

export function OverlayApp() {
  const [snap, setSnap] = useState<OverlaySnapshot>(INITIAL_SNAPSHOT);
  const [level, setLevel] = useState(0);
  const captionRef = useRef<HTMLDivElement>(null);
  const sessionFloorFontRef = useRef<number | null>(null);
  const lastCaptionRef = useRef<{ finalText: string; interimText: string }>({
    finalText: "",
    interimText: "",
  });

  const baseFontSize = Math.min(28, Math.max(12, snap.liveFontSize || 15));
  const maxBoxHeight = Math.min(280, Math.max(96, snap.liveBoxHeight || 156));
  const safeMonitorMax = Math.min(920, Math.max(320, snap.maxOverlayWidth || 920));
  const maxBoxWidth = Math.min(safeMonitorMax, Math.max(320, snap.liveBoxWidth || 640));

  const prevLayoutRef = useRef({ baseFontSize, maxBoxWidth, maxBoxHeight });

  const [effectiveFontSize, setEffectiveFontSize] = useState(baseFontSize);
  const [isOverflowing, setIsOverflowing] = useState(false);

  useEffect(() => {
    document.body.classList.add("overlay-body");
    let unState: (() => void) | undefined;
    let unLevel: (() => void) | undefined;

    api
      .getOverlaySnapshot()
      .then((s) => setSnap({ ...INITIAL_SNAPSHOT, ...s }))
      .catch(() => {});
    api
      .onState((s) => {
        setSnap({ ...INITIAL_SNAPSHOT, ...s });
        if (s.phase !== "RECORDING") {
          setLevel(0);
        }
      })
      .then((fn) => (unState = fn));
    api.onLevel((lvl) => setLevel(lvl)).then((fn) => (unLevel = fn));

    return () => {
      document.body.classList.remove("overlay-body");
      unState?.();
      unLevel?.();
    };
  }, []);

  const showCaption =
    snap.phase === "RECORDING" &&
    snap.isLive &&
    (snap.previewFinal.length > 0 || snap.previewInterim.length > 0);

  if (showCaption) {
    lastCaptionRef.current = {
      finalText: snap.previewFinal,
      interimText: snap.previewInterim,
    };
  }

  // Auto-grow up to maxBoxWidth & maxBoxHeight, then monotonically shrink font size
  // down to ~72% of baseFontSize (min 11px) within a recording session so interim
  // flickers never bounce the font size back up. Slider adjustments reset the floor
  // immediately so preview changes apply both upward and downward.
  useLayoutEffect(() => {
    const layoutChanged =
      prevLayoutRef.current.baseFontSize !== baseFontSize ||
      prevLayoutRef.current.maxBoxWidth !== maxBoxWidth ||
      prevLayoutRef.current.maxBoxHeight !== maxBoxHeight;
    if (layoutChanged) {
      prevLayoutRef.current = { baseFontSize, maxBoxWidth, maxBoxHeight };
      sessionFloorFontRef.current = null;
    }

    if (snap.phase !== "RECORDING") {
      sessionFloorFontRef.current = null;
    }

    const el = captionRef.current;
    if (!showCaption || !el) {
      if (snap.phase === "IDLE" || layoutChanged) {
        setEffectiveFontSize(baseFontSize);
        setIsOverflowing(false);
      }
      return;
    }

    const minFontSize = Math.max(11, Math.round(baseFontSize * 0.72));
    const startSize = Math.max(
      minFontSize,
      Math.min(baseFontSize, sessionFloorFontRef.current ?? baseFontSize)
    );
    let chosen = startSize;

    // Measure synchronously starting from the session floor (or baseFontSize) downward.
    for (let size = startSize; size >= minFontSize; size -= 1) {
      el.style.fontSize = `${size}px`;
      if (el.scrollHeight <= maxBoxHeight + 1) {
        chosen = size;
        break;
      }
      chosen = size;
    }

    sessionFloorFontRef.current = chosen;
    el.style.fontSize = `${chosen}px`;
    const overflowing = el.scrollHeight > maxBoxHeight + 1;

    setEffectiveFontSize(chosen);
    setIsOverflowing(overflowing);

    if (overflowing) {
      el.scrollTop = el.scrollHeight;
    } else {
      el.scrollTop = 0;
    }
  }, [
    showCaption,
    snap.phase,
    snap.previewFinal,
    snap.previewInterim,
    baseFontSize,
    maxBoxWidth,
    maxBoxHeight,
  ]);

  const pillClasses = [
    "overlay-pill",
    snap.phase === "RECORDING" ? "recording" : "",
    snap.phase === "DONE" ? "done" : "",
    snap.isEditMode ? "edit" : "",
    snap.phase === "ERROR" ? "error" : "",
    snap.phase === "IDLE" ? "idle" : "",
  ]
    .filter(Boolean)
    .join(" ");

  const displayedFinal = showCaption
    ? snap.previewFinal
    : lastCaptionRef.current.finalText;
  const displayedInterim = showCaption
    ? snap.previewInterim
    : lastCaptionRef.current.interimText;

  return (
    <div className="overlay-root">
      <div
        className={`overlay-caption ${isOverflowing ? "overflowing" : ""}`}
        hidden={!showCaption}
        aria-hidden={!showCaption}
        ref={captionRef}
        style={{
          fontSize: `${effectiveFontSize}px`,
          maxWidth: `${maxBoxWidth}px`,
          maxHeight: `${maxBoxHeight}px`,
        }}
      >
        <span>{displayedFinal}</span>
        <span className="interim">{displayedInterim}</span>
      </div>

      <div className={pillClasses}>
        {snap.phase === "IDLE" && (
          <span style={{ color: "var(--aqua)", display: "flex" }}>
            <WaveIcon size={18} />
          </span>
        )}

        {snap.phase === "RECORDING" && (
          <>
            <div className="wave-bars" aria-hidden="true">
              {BAR_WEIGHTS.map((w, i) => {
                const h = Math.max(4, Math.min(20, 4 + level * 16 * w + (i === 2 ? 2 : 0)));
                return <div key={i} className="wave-bar" style={{ height: `${h}px` }} />;
              })}
            </div>
            {snap.isEditMode && <span className="overlay-edit-badge">EDIT</span>}
            {snap.isLive && <span className="overlay-live-badge">LIVE</span>}
            <span className="overlay-status">
              {snap.statusMessage || (snap.isEditMode ? `${snap.selectedChars}文字を選択中` : "聞き取り中…")}
            </span>
          </>
        )}

        {snap.phase === "PROCESSING" && (
          <>
            <div className="overlay-spinner" />
            {snap.isEditMode && <span className="overlay-edit-badge">EDIT</span>}
            <span className="overlay-status">{snap.statusMessage || "文字起こし中…"}</span>
          </>
        )}

        {snap.phase === "DONE" && (
          <>
            <span style={{ color: "var(--success)", display: "flex" }}>
              <CheckIcon size={15} />
            </span>
            <span className="overlay-status">{snap.statusMessage || "入力しました"}</span>
          </>
        )}

        {snap.phase === "ERROR" && (
          <>
            <span style={{ color: "var(--error)", display: "flex" }}>
              <CloseIcon size={14} />
            </span>
            <span className="overlay-status" style={{ color: "var(--error)" }}>
              {snap.statusMessage || "エラーが発生しました"}
            </span>
          </>
        )}
      </div>
    </div>
  );
}
