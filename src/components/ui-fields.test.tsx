import { render } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";
import { Textarea } from "./ui-fields";

describe("Textarea", () => {
  beforeAll(() => {
    Object.defineProperty(HTMLTextAreaElement.prototype, "scrollHeight", {
      configurable: true,
      get(this: HTMLTextAreaElement) {
        return this.value.includes("\n") ? 60 : 40;
      },
    });
  });

  it("grows with a line break", () => {
    const { container, rerender } = render(<Textarea value="one" onChange={() => {}} />);
    const el = container.querySelector("textarea")!;
    const before = Number.parseFloat(el.style.height);
    rerender(<Textarea value={"one\ntwo"} onChange={() => {}} />);
    expect(Number.parseFloat(el.style.height)).toBeGreaterThan(before);
  });
});
