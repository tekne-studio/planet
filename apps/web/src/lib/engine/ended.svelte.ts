/**
 * Whether the engine ended, by a panic or its GPU lost: `index.ts` writes it
 * as the engine says so. It is the page's, for good: only a page loaded anew
 * has another engine.
 */
export const ended = $state({ is: false });
