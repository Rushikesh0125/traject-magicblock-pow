/* Generates a typed @solana/kit client for the line markets program (onchain/line-markets) from its Anchor IDL (via Codama).
   Refresh the IDL first: `anchor idl build -p line_markets -o target/idl/line_markets.json` in onchain/line-markets, then copy it to src/line_markets.idl.json. */
import { cpSync, readFileSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { rootNodeFromAnchor } from "@codama/nodes-from-anchor";
import { renderVisitor } from "@codama/renderers-js";
import { createFromRoot } from "codama";

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const idl = JSON.parse(readFileSync(here("../src/line_markets.idl.json"), "utf8"));
const codama = createFromRoot(rootNodeFromAnchor(idl));
const out = here("../.codama");
await codama.accept(renderVisitor(out, { formatCode: false, deleteFolderBeforeRendering: true }));
rmSync(here("../src/generated"), { recursive: true, force: true });
cpSync(`${out}/src/generated`, here("../src/generated"), { recursive: true });
rmSync(out, { recursive: true, force: true });
console.log("generated src/generated");
