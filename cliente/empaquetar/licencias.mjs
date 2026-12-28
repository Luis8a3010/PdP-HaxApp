// Junta las licencias de todo lo que lleva dentro el programa: node licencias.mjs SALIDA
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const client = dirname(dirname(fileURLToPath(import.meta.url)));
const cargo = (...args) => execFileSync("cargo", args, { cwd: client, encoding: "utf8", maxBuffer: 1 << 28 });
const target = "x86_64-pc-windows-msvc";
const { packages } = JSON.parse(cargo("metadata", "--format-version=1", "--locked", "--filter-platform", target));
const tree = cargo("tree", "--locked", "-p", "app", "-e", "normal", "--target", target, "--prefix=none", "--format", "{p}");
const used = new Set(tree.split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")));

const texts = new Map();
const add = (text, who) => texts.set(text, [...(texts.get(text) ?? []), who]);
const list = [];
for (const p of packages.filter((p) => p.source && used.has(`${p.name} v${p.version}`))) {
  const who = `${p.name} ${p.version}`;
  list.push(`${who} - ${p.license ?? "ver su texto"} - ${p.repository ?? `https://crates.io/crates/${p.name}`}`);
  const folder = dirname(p.manifest_path);
  // Las letras que trae egui guardan sus licencias en su propia carpeta.
  for (const place of [folder, join(folder, "fonts")].filter(existsSync)) {
    for (const file of readdirSync(place, { withFileTypes: true })) {
      if (!file.isFile() || !/^(licen[sc]e|copying|copyright|notice|unlicense|ofl|ufl)|-OFL|\.(txt)$/i.test(file.name)) continue;
      add(readFileSync(join(place, file.name), "utf8").replaceAll("\r\n", "\n").trim(), who);
    }
  }
}
for (const folder of ["letras", "banderas"].map((name) => join(client, "app", name))) {
  for (const file of readdirSync(folder).filter((name) => /-(OFL|MIT)\.txt$/.test(name))) {
    add(readFileSync(join(folder, file), "utf8").replaceAll("\r\n", "\n").trim(), file);
  }
}
const line = "=".repeat(80);
const body = [...texts].map(([text, who]) => `${line}\n${who.join(", ")}\n${line}\n\n${text}`).join("\n\n");
const head = "PdP HaxApp - software de terceros / third-party software / software de terceiros";
writeFileSync(process.argv[2], `${head}\n\n${list.sort().join("\n")}\n\n${body}\n`.replaceAll("\n", "\r\n"));
console.log(`${list.length} bibliotecas, ${texts.size} textos`);
