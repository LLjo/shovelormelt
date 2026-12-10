// openapi.json against the official OpenAPI 3.1 schema.
// The Rust tests check that the responses match it (src/api/tests/schema.rs).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { Validator } from '@seriousme/openapi-schema-validator';

test('openapi.json is a valid OpenAPI 3.1 document', async () => {
	const validator = new Validator();
	const res = await validator.validate(fileURLToPath(new URL('../openapi.json', import.meta.url)));
	assert.ok(res.valid, JSON.stringify(res.errors, null, 2));
	assert.equal(validator.version, '3.1');
});
