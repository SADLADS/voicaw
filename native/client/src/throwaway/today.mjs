// Today's app, as another device of the same account: node today.mjs <API> <what> <JSON>. Says what came of it as JSON.
import { createHmac } from 'node:crypto';
import { createRequire } from 'node:module';
import { loginUser, registerUser } from '../../../../server/test/helpers/authFlow.js';

const require = createRequire(new URL('../../../../server/package.json', import.meta.url));
const request = require('supertest');
const [api, what, input] = process.argv.slice(2);
const { username, password, recoveryCode, terms, secret, token } = JSON.parse(input);

const doings = {
  async register() {
    const { response, keys } = await registerUser(api, request, username, password, { recoveryCode, acceptedTerms: terms });
    return { status: response.status, keys };
  },
  async login() {
    const { response, keys } = await loginUser(api, request, username, password);
    return { status: response.status, keys, id: response.body.id, token: response.body.token };
  },
  // The same login, given out two days ago (the secret is e2e/start-api.mjs's).
  aged() {
    const jwt = require('jsonwebtoken');
    const claims = jwt.decode(token);
    return jwt.sign({ ...claims, iat: claims.iat - 2 * 86400 }, 'e2e-only-secret');
  },
  // The authenticator's code for now, and for the next half minute (each works once).
  codes() {
    const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
    const bits = [...secret].map((letter) => letters.indexOf(letter).toString(2).padStart(5, '0')).join('');
    const key = Buffer.from(bits.match(/.{8}/g).map((byte) => parseInt(byte, 2)));
    return [0, 1].map((later) => {
      const step = Buffer.alloc(8);
      step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000) + later));
      const mac = createHmac('sha1', key).update(step).digest();
      return String((mac.readUInt32BE(mac[19] & 15) & 0x7fffffff) % 1e6).padStart(6, '0');
    });
  },
};
console.log(JSON.stringify(await doings[what]()));
