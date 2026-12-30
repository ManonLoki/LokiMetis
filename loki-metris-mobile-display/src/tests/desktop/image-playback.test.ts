import { pathToFileURL } from "url";
import { expect, open, test, type App } from "nsh/test";

function state(app: App) {
  return JSON.parse(app.storage()["test.imagePlaybackState"] ?? "{}");
}

async function imageApp(source: string, reducedMotion = false) {
  const app = await open("./image-playback-app.tsx", {
    width: 488, height: 368, reducedMotion, network: {},
    storage: { "test.imagePlayback": JSON.stringify({ source }) },
  });
  await app.waitFor("image-playback-a");
  await app.waitFor("image-playback-b");
  return app;
}

const origin = import.meta.url;
const base = origin.startsWith("file:") ? origin : pathToFileURL(origin).href;
const gif = new URL("../fixtures/assets/two-frame.gif", base).href;

test("two NSH image views can pause independently and follow the foreground", async () => {
  const app = await imageApp(gif);
  await app.waitUntil(() => state(app).activeA === true);
  expect(state(app).activeB).toBe(false);
  await app.press("image-toggle-a");
  await app.press("image-toggle-b");
  await app.waitUntil(() => state(app).activeB === true);
  expect(state(app).activeA).toBe(false);
  await app.press("image-toggle-foreground");
  await app.waitUntil(() => state(app).foreground === false);
  await app.press("image-toggle-foreground");
  await app.waitUntil(() => state(app).foreground === true);
  expect(state(app).error).toBe("");
});

test("system reduced motion keeps the configured image visible", async () => {
  const app = await imageApp(gif, true);
  await app.waitUntil(() => state(app).reducedMotion === true);
  expect(app.shows("image-playback-a")).toBe(true);
  expect(state(app).error).toBe("");
});

test("an invalid GIF reports a native component error without falling back to a URL", async () => {
  const app = await imageApp("data:image/gif;base64,R0lGODlh");
  await app.waitUntil(() => !!state(app).error);
  expect(state(app).loadedA).toBe(false);
  expect(state(app).loadedB).toBe(false);
});
