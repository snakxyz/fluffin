import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

// jsdom has no layout or media queries.
vi.stubGlobal("matchMedia", (q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {} }));
vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
// Newer Chromium returns a promise from scrolling, so the tests do too.
Element.prototype.scrollTo = () => Promise.resolve() as never;
Element.prototype.scrollIntoView = () => Promise.resolve() as never;
afterEach(cleanup);
