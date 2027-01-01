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
};

const BAR_WEIGHTS = [0.45, 0.78, 1.0, 0.72, 0.42];
const MAX_CAPTION_HEIGHT = 156;

export function OverlayApp() {
  const [snap, setSnap] = useState<OverlaySnapshot>(INITIAL_SNAPSHOT);
  const [level, setLevel] = useState(0);
  const captionRef = useRef<HTMLDivElement>(null);

  const baseFontSize = Math.min(28, Math.max(12, snap.liveFontSize || 15));
  const maxBoxWidth = Math.min(920, Math.max(360, snap.liveBoxWidth || 640));

  const [effectiveFontSize, setEffectiveFontSize] = useState(baseFontSize);
  const [isOverflowing, setIsOverflowing] = useState(false);

  useEffect(() => {
    document.body.classList.add("overlay-body");
    let unState: (() => void) | undefined;
    let unLevel: (() => void) | undefined;

    api.getOverlaySnapshot().then(setSnap).catch(() => {});
    api.onState((s) => {
      setSnap(s);
      if (s.phase !== "RECORDING") {
        setLevel(0);
      }
    }).then((fn) => (unState = fn));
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

  // Auto-grow up to maxBoxWidth & MAX_CAPTION_HEIGHT, then shrink font size down to
  // ~72% of baseFontSize (min 11px). If text still overflows, fade out the top edge
  // and keep the newest line pinned at the bottom without showing a scrollbar.
  useLayoutEffect(() => {
    const el = captionRef.current;
    if (!showCaption || !el) {
      setEffectiveFontSize(baseFontSize);
      setIsOverflowing(false);
      return;
    }

    const minFontSize = Math.max(11, Math.round(baseFontSize * 0.72));
    let chosen = baseFontSize;

    // Measure synchronously starting from baseFontSize downward.
    for (let size = baseFontSize; size >= minFontSize; size -= 1) {
      el.style.fontSize = `${size}px`;
      if (el.scrollHeight <= MAX_CAPTION_HEIGHT + 1) {
        chosen = size;
        break;
      }
      chosen = size;
    }

    el.style.fontSize = `${chosen}px`;
    const overflowing = el.scrollHeight > MAX_CAPTION_HEIGHT + 1;

    setEffectiveFontSize(chosen);
    setIsOverflowing(overflowing);

    if (overflowing) {
      el.scrollTop = el.scrollHeight;
    } else {
      el.scrollTop = 0;
    }
  }, [showCaption, snap.previewFinal, snap.previewInterim, baseFontSize, maxBoxWidth]);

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

  return (
    <div className="overlay-root">
      {showCaption && (
        <div
          className={`overlay-caption ${isOverflowing ? "overflowing" : ""}`}
          ref={captionRef}
          style={{
            fontSize: `${effectiveFontSize}px`,
            maxWidth: `${maxBoxWidth}px`,
            maxHeight: `${MAX_CAPTION_HEIGHT}px`,
          }}
        >
          <span>{snap.previewFinal}</span>
          <span className="interim">{snap.previewInterim}</span>
        </div>
      )}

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
