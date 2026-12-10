import { createHash } from "node:crypto";
import { readFileSync, realpathSync, writeFileSync } from "node:fs";
import path from "node:path";
import { normalizePath, type Plugin } from "vite";

interface PackageRecord {
  name: string;
  version: string;
  root: string;
}

export function releaseIndex(workspace: string, destination: string): Plugin {
  const target = path.resolve(workspace, "target");
  const report = path.resolve(workspace, destination);
  const relative = path.relative(target, report);
  if (!relative || relative.startsWith("..") || path.isAbsolute(relative)
    || realpathSync(path.dirname(report)).toLowerCase() !== path.dirname(report).toLowerCase()) {
    throw new Error("Release index must use an existing normal directory below target");
  }
  const packages = new Map<string, PackageRecord>();
  function packageFor(identifier: string): string | undefined {
    const file = normalizePath(identifier.split("?", 1)[0] ?? "");
    const marker = "/node_modules/";
    const location = file.lastIndexOf(marker);
    if (location < 0) return undefined;
    const name = /^(?:@[a-z\d_.-]+\/)?[a-z\d_.-]+/i.exec(file.slice(location + marker.length))?.[0];
    if (!name || name.startsWith(".") || name.startsWith("@tsukimi/")) return undefined;
    const root = path.resolve(file.slice(0, location + marker.length), name);
    const metadata = JSON.parse(readFileSync(path.join(root, "package.json"), "utf8")) as { name?: string; version?: string };
    if (metadata.name !== name || !metadata.version) throw new Error("An emitted module has no matching package identity");
    const key = `${name}@${metadata.version}`;
    packages.set(key, { name, version: metadata.version, root });
    return key;
  }
  function dependencies(modules: Iterable<string>): string[] {
    return [...new Set(Array.from(modules, packageFor).filter((value) => value !== undefined))].sort();
  }
  return {
    name: "tsukimi-release-index",
    apply: "build",
    writeBundle(_, bundle) {
      const assets = Object.values(bundle).map((asset) => ({
        name: asset.fileName,
        sha256: createHash("sha256").update(asset.type === "chunk" ? asset.code : asset.source).digest("hex"),
        packages: dependencies(asset.type === "chunk" ? Object.keys(asset.modules) : asset.originalFileNames),
      }));
      const stylePackages = dependencies([...this.getModuleIds()].filter((id) => /\.(?:css|scss|sass|less)(?:\?|$)/.test(id)));
      writeFileSync(report, `${JSON.stringify({ format: 1, packages: [...packages.values()], assets, stylePackages }, null, 2)}\n`, { flag: "wx" });
    },
  };
}
