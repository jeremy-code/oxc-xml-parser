// Greedy test-case reduction: the shortest input found that still shows the mismatch kind.
import { compare, ours, type Kind } from "./oracle.ts";

export function shrink(source: string, kind: Kind): string {
  let current = source;
  const still = (candidates: string[]) => {
    const results = ours(candidates);
    return candidates.findIndex((candidate, i) => candidate.length > 0 && compare(candidate, results[i], kind).includes(kind));
  };
  for (let size = Math.max(1, current.length >> 1); size >= 1; ) {
    const candidates: string[] = [];
    for (let at = 0; at + size <= current.length; at++) {
      candidates.push((current.slice(0, at) + current.slice(at + size)).toWellFormed());
    }
    const hit = candidates.length ? still(candidates) : -1;
    if (hit >= 0) current = candidates[hit];
    else size = size >> 1;
    if (current.length <= 1) break;
  }
  return current;
}
