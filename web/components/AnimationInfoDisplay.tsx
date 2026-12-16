import { AnimationInfo } from "@/animationInfo.ts";
import { formatDuration, formatFileSize } from "@/utils.ts";
import { Show } from "solid-js";

export default function AnimationInfoDisplay(props: Partial<AnimationInfo> & { file?: File }) {
  return (
    <div class="text-gray-300">
      <div class="flex items-center justify-between">
        <Show when={props.width && props.height}>
          <div>
            <span class="font-semibold">{props.width}</span> x <span class="font-semibold">{props.height}</span> px
          </div>
        </Show>
        <Show when={props.duration}>
          <div>
            Length: <span class="font-semibold">{formatDuration(props.duration!, { format: "hms" })}</span>
          </div>
        </Show>
      </div>
      <div class="flex items-center justify-between">
        <Show when={props.file}>
          <div>
            <span>{formatFileSize(props.file!.size)}</span>
          </div>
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
