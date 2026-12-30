// One slot per immutable query key. Native I/O can finish after its consumer disappears.
export function createReadSlot(read) {
  const observers = new Set();
  let state = { pending: false };
  let shown = true, dirty = true, queued = false, disposed = false;
  let current;

  function publish(next) {
    state = next;
    for (const listener of observers) listener(next);
  }

  function schedule() {
    if (queued || disposed || !shown || !dirty || !observers.size) return;
    queued = true;
    Promise.resolve().then(() => {
      queued = false;
      if (disposed || !shown || !dirty || !observers.size) return;
      dirty = false;
      const task = current = Promise.resolve().then(read);
      const finish = result => {
        if (task !== current) return;
        current = undefined;
        publish({ ...result, pending: false });
      };
      task.then(data => finish({ data }), error => finish({ data: state.data, error }));
      publish({ data: state.data, pending: true });
    });
  }

  return {
    observe(listener) {
      if (disposed) throw new Error('disposed');
      const notify = next => listener(next);
      observers.add(notify);
      notify(state);
      schedule();
      return () => {
        if (observers.delete(notify) && !observers.size) {
          current = undefined;
          dirty = true;
          state = { data: state.data, pending: false };
        }
      };
    },
    invalidate() {
      dirty = true;
      current = undefined;
      schedule();
    },
    visible(value) {
      shown = value;
      schedule();
    },
    dispose() {
      disposed = true;
      current = undefined;
      observers.clear();
      state = { pending: false };
    },
  };
}
