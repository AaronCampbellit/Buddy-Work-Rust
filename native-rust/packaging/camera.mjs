import {createHash} from "node:crypto";
import {mkdir, readFile, writeFile} from "node:fs/promises";
import path from "node:path";
import {isDeepStrictEqual} from "node:util";

const pin = new URL("../src/devices/component-manifest.json", import.meta.url);
const files = [
  "BuddyCameraHost.exe", "BuddyCameraSource.dll", "ai/manifest.json",
  "ai/onnxruntime.dll", "ai/onnxruntime_providers_shared.dll", "ai/person-segmentation.onnx",
  "ai/ONNX-RUNTIME-LICENSE.txt", "ai/ONNX-RUNTIME-NOTICES.txt", "ai/PERSON-MODEL-LICENSE.txt",
];

export async function stageCamera(source, app) {
  const manifest = await readFile(pin, "utf8");
  const {hashes} = JSON.parse(manifest);
  const supplied = JSON.parse(await readFile(path.join(source, "component-manifest.json"), "utf8"));
  // The published preview also has historical repository metadata. Only the
  // pinned set of file names and digests determines compatibility.
  if (!isDeepStrictEqual(Object.keys(hashes).sort(), [...files].sort()) ||
      !isDeepStrictEqual(hashes, supplied.hashes)) {
    throw Error("Camera files differ from Buddy's pinned manifest. Review the camera build before packaging.");
  }
  const binary = await readFile(path.join(app, "Buddy.exe"));
  const destination = path.join(app, "camera");
  const verified = new Map();
  for (const name of files) {
    const bytes = await readFile(path.join(source, name));
    const digest = createHash("sha256").update(bytes).digest("hex");
    if (digest !== hashes[name]) throw Error("Camera verification failed for " + name);
    if (!binary.includes(digest)) throw Error("Rebuild Buddy with the current camera manifest before packaging.");
    verified.set(name, bytes);
  }
  await mkdir(path.join(destination, "ai"), {recursive:true});
  for (const [name, bytes] of verified) {
    await writeFile(path.join(destination, name), bytes);
  }
  await writeFile(path.join(destination, "component-manifest.json"), manifest);
}
