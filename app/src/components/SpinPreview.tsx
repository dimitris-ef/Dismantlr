import { useState } from "react";
import { fileUrl } from "../api";

/** Frames in a turntable strip, rendered by workers/unreal/export_asset.py. */
const FRAMES = 24;

interface Props {
  thumbnail: string | null;
  turntable: string | null;
}

/**
 * Shows the thumbnail; while the mouse is over it, the model turns with the mouse's
 * horizontal position, using the Unreal-rendered turntable strip.
 */
export function SpinPreview({ thumbnail, turntable }: Props) {
  const [frame, setFrame] = useState<number | null>(null);

  if (!thumbnail) return <span>No preview</span>;

  const onMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!turntable) return;
    const box = e.currentTarget.getBoundingClientRect();
    const t = Math.min(Math.max((e.clientX - box.left) / box.width, 0), 0.999);
    setFrame(Math.floor(t * FRAMES));
  };

  return (
    <div className="spin" onMouseMove={onMove} onMouseLeave={() => setFrame(null)}>
      <img src={fileUrl(thumbnail)} alt="" loading="lazy" draggable={false} />
      {turntable && frame !== null && (
        <div
          className="spin-strip"
          style={{
            backgroundImage: `url("${fileUrl(turntable)}")`,
            backgroundSize: `${FRAMES * 100}% 100%`,
            backgroundPosition: `${(frame / (FRAMES - 1)) * 100}% 0`,
          }}
        />
      )}
    </div>
  );
}
