import assert from "node:assert/strict";

export function standaloneSchema(api, name) {
  const definitions = {};
  const pending = [name];
  function normalize(value) {
    if (Array.isArray(value)) return value.map(normalize);
    if (value !== null && typeof value === "object") {
      if (Object.hasOwn(value, "$ref")) {
        const match = /^#\/components\/schemas\/([A-Za-z0-9_]+)$/.exec(value.$ref);
        assert.ok(match && Object.hasOwn(api.components.schemas, match[1]), `Invalid DTO reference ${value.$ref}`);
        pending.push(match[1]);
        return { ...value, $ref: `#/$defs/${match[1]}` };
      }
      return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, normalize(item)]));
    }
    return value;
  }
  while (pending.length) {
    const next = pending.pop();
    if (!Object.hasOwn(definitions, next)) {
      assert.ok(Object.hasOwn(api.components.schemas, next), `Unknown schema ${next}`);
      definitions[next] = normalize(api.components.schemas[next]);
    }
  }
  return { $schema: api.jsonSchemaDialect, $ref: `#/$defs/${name}`, $defs: definitions };
}
