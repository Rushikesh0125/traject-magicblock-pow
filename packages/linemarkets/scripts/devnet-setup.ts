/* One-time devnet setup for the line markets program (idempotent: re-run to finish a partial setup).
   1. Creates the test-USDC mint (6 decimals, the admin mints faucet money) and writes it to src/devnet.json.
   2. init_config: fee 5%, the Asia ER validator, the bank and its ephemeral token account, moved into the ER.
   3. init_round + delegate_round for every coin × length × slot (3 × 3 × 3 = 27 reusable market slots).
   Admin key: onchain/line-markets/.secrets/devnet-admin.json (devnet SOL only; never a mainnet key).
   Run: pnpm --filter @easyperp/linemarkets exec tsx scripts/devnet-setup.ts */
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { deriveEphemeralAta, deriveVault, deriveVaultAta, DELEGATION_PROGRAM_ID, EPHEMERAL_SPL_TOKEN_PROGRAM_ID } from "@magicblock-labs/ephemeral-rollups-kit";
import { type Instruction, address, createKeyPairSignerFromBytes, createSolanaRpc, generateKeyPairSigner, getProgramDerivedAddress, getAddressEncoder } from "@solana/kit";
import { getSetComputeUnitLimitInstruction } from "@solana-program/compute-budget";
import { getCreateAccountInstruction } from "@solana-program/system";
import { getInitializeMint2Instruction, getMintSize, TOKEN_PROGRAM_ADDRESS } from "@solana-program/token";
import {
  bankAddress,
  configAddress,
  findRoundPda,
  getDelegateRoundInstructionAsync,
  getInitConfigInstructionAsync,
  getInitRoundInstruction,
  LM,
  LM_DEVNET,
  LM_SYMS,
} from "../src/index";
import { send } from "../src/send";

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const keyPath = here("../../../onchain/line-markets/.secrets/devnet-admin.json");
const deployPath = here("../src/devnet.json");
const admin = await createKeyPairSignerFromBytes(new Uint8Array(JSON.parse(readFileSync(keyPath, "utf8"))));
const rpc = createSolanaRpc(LM_DEVNET.base);
const cu = (units: number) => getSetComputeUnitLimitInstruction({ units });
const enc = getAddressEncoder();
const pda = async (seeds: Uint8Array[], programAddress: string) =>
  (await getProgramDerivedAddress({ programAddress: address(programAddress), seeds }))[0];
const exists = async (a: string) => (await rpc.getAccountInfo(address(a), { encoding: "base64" }).send()).value;

console.log("admin", admin.address, "balance", Number((await rpc.getBalance(admin.address).send()).value) / 1e9, "SOL");

// 1. Mint
let deploy: { mint?: string } = existsSync(deployPath) ? JSON.parse(readFileSync(deployPath, "utf8")) : {};
if (!deploy.mint) {
  const mint = await generateKeyPairSigner();
  const space = getMintSize();
  const lamports = await rpc.getMinimumBalanceForRentExemption(BigInt(space)).send();
  await send(
    rpc,
    [
      getCreateAccountInstruction({ payer: admin, newAccount: mint, lamports, space, programAddress: TOKEN_PROGRAM_ADDRESS }),
      getInitializeMint2Instruction({ mint: mint.address, decimals: LM.decimals, mintAuthority: admin.address, freezeAuthority: null }),
    ],
    [admin, mint],
  );
  deploy = { mint: mint.address };
  writeFileSync(deployPath, `${JSON.stringify(deploy, null, 2)}\n`);
  console.log("created test USDC mint", mint.address);
}
const mint = address(deploy.mint!);

// 2. Config and bank
const config = await configAddress();
if (!(await exists(config))) {
  const bank = await bankAddress(mint);
  const [bankEata] = await deriveEphemeralAta(config, mint);
  const [vault] = await deriveVault(mint);
  const [vaultEata] = await deriveEphemeralAta(vault, mint);
  const vaultAta = await deriveVaultAta(mint, vault, TOKEN_PROGRAM_ADDRESS);
  const te = new TextEncoder();
  const ix = await getInitConfigInstructionAsync({
    admin,
    mint,
    config,
    bank,
    bankEata,
    vault,
    vaultEata,
    vaultAta,
    bankEataBuffer: await pda([te.encode("buffer"), enc.encode(bankEata) as Uint8Array], EPHEMERAL_SPL_TOKEN_PROGRAM_ID),
    bankEataRecord: await pda([te.encode("delegation"), enc.encode(bankEata) as Uint8Array], DELEGATION_PROGRAM_ID),
    bankEataMetadata: await pda([te.encode("delegation-metadata"), enc.encode(bankEata) as Uint8Array], DELEGATION_PROGRAM_ID),
    feeBps: 500,
    validator: LM_DEVNET.validator,
  });
  console.log("init_config", await send(rpc, [cu(600_000), ix], [admin]));
}
console.log("config", config, "bank", await bankAddress(mint));

// 3. Market slots
for (const sym of LM_SYMS) {
  for (const len of LM.lens) {
    for (let slot = 0; slot < 3; slot++) {
      const round = await findRoundPda(sym, len, slot);
      const acct = await exists(round);
      if (acct && acct.owner === DELEGATION_PROGRAM_ID) continue;
      const s = LM_SYMS.indexOf(sym);
      const ixs: Instruction[] = [cu(400_000)];
      if (!acct) ixs.push(getInitRoundInstruction({ payer: admin, round, sym: s, len, slot }));
      ixs.push(await getDelegateRoundInstructionAsync({ payer: admin, round, sym: s, len, slot }));
      console.log(`round ${sym}-${len}-${slot}`, round, await send(rpc, ixs, [admin]));
    }
  }
}
console.log("done; balance", Number((await rpc.getBalance(admin.address).send()).value) / 1e9, "SOL");
