import { afterEach, describe, expect, it } from "vitest";
import { isOffline, resetOnline, setOffline, subscribeOnline } from "./online";

describe("online 广播站", () => {
  afterEach(() => {
    resetOnline();
  });

  it("初始在线", () => {
    expect(isOffline()).toBe(false);
  });

  it("断线广播一次，订阅者数得到数", () => {
    let calls = 0;
    const unsubscribe = subscribeOnline(() => {
      calls += 1;
    });
    setOffline(true);
    expect(isOffline()).toBe(true);
    expect(calls).toBe(1);
    unsubscribe();
    setOffline(false);
    expect(calls).toBe(1);
  });

  it("状态没变不广播——轮询每 5 秒戳一次不该抖 React", () => {
    let calls = 0;
    subscribeOnline(() => {
      calls += 1;
    });
    setOffline(true);
    setOffline(true);
    setOffline(true);
    expect(calls).toBe(1);
    setOffline(false);
    expect(calls).toBe(2);
  });
});