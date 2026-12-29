import assert from "node:assert/strict";
import {copyFile, mkdir, mkdtemp, readFile, rm, writeFile} from "node:fs/promises";
import {tmpdir} from "node:os";
import path from "node:path";
import test from "node:test";
import {stageCamera} from "../packaging/camera.mjs";

const payload = process.env.BUDDY_TEST_PAYLOAD;
const pin = new URL("../src/devices/component-manifest.json", import.meta.url);

test("package the extracted Buddy camera and reject mismatched inputs", {
  skip: payload ? false : "Set BUDDY_TEST_PAYLOAD to the extracted Buddy folder",
}, async (t) => {
  const tmp = await mkdtemp(path.join(tmpdir(), "buddy-camera-test-"));
  t.after(() => rm(tmp, {recursive:true}));
  const original = path.join(payload, "camera");
  const camera = path.join(tmp, "camera");
  const exe = path.join(tmp, "Buddy.exe");
  const manifest = path.join(camera, "component-manifest.json");
  const packaged = path.join(tmp, "second-build");
  await copyFile(path.join(payload, "Buddy.exe"), exe);
  await stageCamera(original, tmp);
  assert.deepEqual(await readFile(manifest), await readFile(pin));

  // The second pass uses the local build format, with only hashes in the manifest.
  await mkdir(packaged);
  await copyFile(exe, path.join(packaged, "Buddy.exe"));
  await stageCamera(camera, packaged);
  for (const file of Object.keys(JSON.parse(await readFile(pin)).hashes)) {
    assert.deepEqual(await readFile(path.join(packaged, "camera", file)),
                     await readFile(path.join(original, file)));
  }

  await writeFile(exe, "outdated executable");
  await assert.rejects(stageCamera(original, tmp), /Rebuild Buddy/);
  await writeFile(manifest, '{"hashes":{}}');
  await assert.rejects(stageCamera(camera, packaged), /pinned manifest/);
  await copyFile(pin, manifest);
  const host = path.join(camera, "BuddyCameraHost.exe");
  await writeFile(host, "tampered");
  await assert.rejects(stageCamera(camera, packaged), /verification failed for BuddyCameraHost/);
  await rm(host);
  await assert.rejects(stageCamera(camera, packaged), {code:"ENOENT"});
});
