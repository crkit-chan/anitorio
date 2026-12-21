import { createEffect } from "solid-js";

export interface EventListenerProps<K extends keyof DocumentEventMap> {
  event: K;
  handler(event: DocumentEventMap[K]): void;
}
export default function EventListener<K extends keyof DocumentEventMap>(props: EventListenerProps<K>) {
  createEffect(
    () => ({ event: props.event, handler: props.handler }),
    ({ event, handler }) => {
      document.addEventListener(event, handler);
      return () => document.removeEventListener(event, handler);
    },
  );
  return null;
}
