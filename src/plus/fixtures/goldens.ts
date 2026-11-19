import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "vitest";

const dir = join(__dirname, "../../../plus/fixtures/ctl-envelopes");

export interface GoldenFile {
  argv: string[];
  exitCode: number;
  envelope: {
    ok: boolean;
    command: string;
    data?: unknown;
    error?: { code: string; message: string };
  };
}

/** A golden the Rust contract test writes, by file name without `.json`. */
export function goldenFile(name: string): GoldenFile {
  return JSON.parse(readFileSync(join(dir, `${name}.json`), "utf8")) as GoldenFile;
}

export function golden(name: string): unknown {
  return goldenFile(name).envelope.data;
}

/** The keys of a value, recursively, with an array reduced to the keys of its first element. */
export function shape(value: unknown): unknown {
  if (Array.isArray(value)) return value.length ? [shape(value[0])] : [];
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>)
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([key, inner]) => [key, shape(inner)]),
    );
  }
  return typeof value === "string" ? "text" : value === null ? null : typeof value;
}

export interface KeyDifferences {
  /** Paths below the top level whose keys are compared too, as `plan`, `items[]` or
   * `plan.steps[]`. The top level of an answer is always compared; what is listed here is what
   * the screens read further down. */
  into?: string[];
  /** Key names that may be missing on either side, because the answer only has them sometimes. */
  optional?: string[];
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  !!value && typeof value === "object" && !Array.isArray(value);

/** Where the keys of `actual` differ from the keys of `want`, as `path: what` lines. An array is
 * compared through its first element, and a null or an empty array on either side ends the
 * comparison there. */
export function keyDifferences(
  actual: unknown,
  want: unknown,
  options: KeyDifferences = {},
  path = "",
): string[] {
  const { into = [], optional = [] } = options;
  if (Array.isArray(want) && Array.isArray(actual)) {
    if (!want.length || !actual.length) return [];
    return keyDifferences(actual[0], want[0], options, `${path}[]`);
  }
  if (isObject(want) && isObject(actual)) {
    const found: string[] = [];
    const names = new Set([...Object.keys(want), ...Object.keys(actual)]);
    for (const name of [...names].sort()) {
      const here = path ? `${path}.${name}` : name;
      if (!(name in actual)) {
        if (!optional.includes(name))
          found.push(`${here}: the golden has it, the fixture does not`);
      } else if (!(name in want)) {
        if (!optional.includes(name))
          found.push(`${here}: the fixture has it, the golden does not`);
      } else if (into.includes(here)) {
        found.push(...keyDifferences(actual[name], want[name], options, here));
      } else {
        found.push(...kindDifference(actual[name], want[name], here));
      }
    }
    return found;
  }
  return kindDifference(actual, want, path || "(root)");
}

function kindDifference(actual: unknown, want: unknown, path: string): string[] {
  if (want === null || actual === null) return [];
  const kinds = (value: unknown) => (Array.isArray(value) ? "array" : typeof value);
  return kinds(want) === kinds(actual)
    ? []
    : [`${path}: the golden holds ${kinds(want)}, the fixture ${kinds(actual)}`];
}

export interface Reply {
  ok: boolean;
  data?: unknown;
  error?: { code: string; message: string };
}

/** Collects every difference between fixture answers and Rust goldens in one test, so a failure
 * lists them all and not only the first. */
export function goldenChecks(defaults: KeyDifferences = {}) {
  const found: string[] = [];
  return {
    /** The fixture's answer has the keys, nested ones included, of the Rust golden's data. */
    keys(name: string, reply: Reply, options: KeyDifferences = defaults) {
      if (!reply.ok) {
        found.push(`${name}: the fixture failed with ${reply.error?.message}`);
        return;
      }
      found.push(
        ...keyDifferences(reply.data, golden(name), {
          into: [...(defaults.into ?? []), ...(options.into ?? [])],
          optional: [...(defaults.optional ?? []), ...(options.optional ?? [])],
        }).map((d) => `${name}: ${d}`),
      );
    },
    /** The fixture fails with the error code of the Rust golden. */
    error(name: string, reply: Reply) {
      const want = goldenFile(name).envelope.error?.code;
      if (reply.ok)
        found.push(`${name}: the fixture answered, the golden fails with ${want}`);
      else if (reply.error?.code !== want)
        found.push(`${name}: error code ${reply.error?.code}, the golden has ${want}`);
    },
    /** The listed values of the fixture's answer are the golden's, not only its keys. */
    same(name: string, reply: Reply, fields: string[]) {
      const want = golden(name) as Record<string, unknown>;
      const got = (reply.data ?? {}) as Record<string, unknown>;
      for (const field of fields) {
        if (JSON.stringify(got[field]) !== JSON.stringify(want[field]))
          found.push(
            `${name}: ${field} is ${JSON.stringify(got[field])}, the golden has ${JSON.stringify(want[field])}`,
          );
      }
    },
    /** The fixture's failure says what the golden's does, and carries the data it carries. */
    failure(name: string, reply: Reply & { data?: unknown }) {
      const file = goldenFile(name);
      if (reply.ok) found.push(`${name}: the fixture answered, the golden fails`);
      else if (
        reply.error?.code !== file.envelope.error?.code ||
        reply.error?.message !== file.envelope.error?.message
      )
        found.push(
          `${name}: fails with ${reply.error?.code} "${reply.error?.message}", the golden with ${file.envelope.error?.code} "${file.envelope.error?.message}"`,
        );
      else if (
        JSON.stringify(reply.data ?? null) !== JSON.stringify(file.envelope.data ?? null)
      )
        found.push(
          `${name}: the failure carries ${JSON.stringify(reply.data)}, the golden ${JSON.stringify(file.envelope.data)}`,
        );
    },
    done() {
      expect(found).toEqual([]);
    },
  };
}
