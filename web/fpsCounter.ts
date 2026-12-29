class FpsCounter {
  constructor(
    private _fps: number = 0,
    private _frameTimes: number[] = [],
    private _head = 0,
  ) {
    const frame: FrameRequestCallback = (now) => {
      this._frameTimes.push(now);

      while (this._head < this._frameTimes.length && this._frameTimes[this._head] <= now - 1000) {
        this._head++;
      }

      this._fps = this._frameTimes.length - this._head;

      // Periodically compact the array
      if (this._head > 100 && this._head * 2 > this._frameTimes.length) {
        this._frameTimes.splice(0, this._head);
        this._head = 0;
      }
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }

  get fps() {
    return this._fps;
  }
}

const counter = new FpsCounter();

export function getFps() {
  return counter.fps;
}
