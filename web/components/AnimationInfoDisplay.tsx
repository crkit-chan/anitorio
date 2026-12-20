import { AnimationInfo } from "@/animationInfo.ts";
import { formatDuration, formatFileSize } from "@/utils.ts";
import { createMemo, Show } from "solid-js";

export default function AnimationInfoDisplay(props: Partial<AnimationInfo> & { file?: File; outDim: [number, number] }) {
  const ratio = createMemo(() => Math.max(...props.outDim) / Math.max(props.width!, props.height!));
  const ratioColor = createMemo(() => {
    const value = ratio();
    return value === 1.0 ? "" : `color-mix(in srgb, #ff8888, #88ff88 ${(100 * value ** 0.5).toFixed(1)}%)`;
  });

  return (
    <div class="text-gray-300">
      <div class="flex items-center justify-between">
        <div class="flex gap-3 items-center">
          <div>
            <span class="font-semibold">{props.outDim[0]}</span> x <span class="font-semibold">{props.outDim[1]}</span> px
          </div>
          <div class="flex items-center h-6!">
            <div class="font-mono text-gray-100 text-sm self-end mb-[--spacing(0.4)]">
              (<span style={{ color: ratioColor() }}>{(ratio() * 100.0).toFixed(1)}%</span>)
            </div>
          </div>
        </div>

        <Show when={props.duration}>
          {(duration) => (
            <div>
              Length: <span class="font-semibold">{formatDuration(duration(), { format: "hms" })}</span>
            </div>
          )}
        </Show>
      </div>
      <div class="flex items-center justify-between">
        <Show when={props.file}>
          {(file) => (
            <div>
              <span>{formatFileSize(file().size)}</span>
            </div>
          )}
        </Show>
        <Show when={props.frames && props.duration}>
          <div>
            Frames: <span class="font-semibold">{props.frames?.toLocaleString()}</span> (~
            {Math.round((10 * (props.frames! * 1000)) / props.duration!) / 10} FPS)
          </div>
        </Show>
      </div>
    </div>
  );
}
export { AnimationInfoDisplay };
