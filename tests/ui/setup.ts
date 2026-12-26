// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

vi.stubGlobal("matchMedia", (q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {} }));
vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
Element.prototype.scrollTo = () => Promise.resolve() as never;
Element.prototype.scrollIntoView = () => Promise.resolve() as never;
afterEach(cleanup);
