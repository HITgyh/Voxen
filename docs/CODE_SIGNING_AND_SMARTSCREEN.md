# Code Signing and Windows SmartScreen Assessment

Date: 2026-12-16
Scope: Voxen v0.1.1 Windows x64 release artifacts and public distribution readiness. This document is
an engineering assessment, not legal advice.

## 1. Current signing status (verified on build artifacts)

Checked with PowerShell `Get-AuthenticodeSignature` on the built/installed v0.1.1 artifacts:

| Artifact | Authenticode status | Publisher/signer |
|---|---|---|
| `release-assets/Voxen_0.1.1_x64-setup.exe` (NSIS installer) | **NotSigned** | — |
| Installed `voxen.exe` (and `target/release/voxen.exe`) | **NotSigned** | — |
| Installed `uninstall.exe` | **NotSigned** | — |
| `nemo-speech/bin/nemo_speech_asr_c.dll`, `nemo_speech_asr.dll`, `nemo_speech_speechlm.dll` | NotSigned | — |
| `nemo-speech/bin/ggml*.dll`, `llama*.dll` | NotSigned | — |
| `nemo-speech/bin/cublas64_13.dll`, `cublasLt64_13.dll` | **Valid** | NVIDIA Corporation |
| `nemo-speech/bin/msvcp140*.dll`, `vcruntime140*.dll`, `concrt140.dll`, `vcomp140.dll` | **Valid** | Microsoft Corporation (file version 14.44.35211.0) |
| `onnxruntime/onnxruntime.dll` (1.28.2) | NotSigned | — |
| `vad/silero_vad.onnx` | N/A (data file; no Authenticode) | — |

Conclusion: **Voxen's installer and executables are unsigned**, and several bundled third-party
DLLs are also unsigned (NeMo/ggml/llama/ONNX Runtime). NVIDIA CUDA and Microsoft VC++ runtime DLLs
carry valid vendor signatures. No signing certificate, private key, or publisher identity has been
created, purchased, or committed.

## 2. What users may see on Windows

Because the installer and app are unsigned and new (no established download reputation):

- **Microsoft Defender SmartScreen** may show a warning such as “Windows protected your PC” /
  “Microsoft Defender SmartScreen prevented an unrecognized app from starting”, with publisher
  shown as unknown. Users can inspect **More info** and choose whether to run it. Microsoft's
  documentation states that unsigned files can be treated as higher risk and may trigger a strong
  SmartScreen block until reputation exists.
- **Windows Smart App Control (SAC)** on a clean Windows 11 install can be stricter than
  SmartScreen. If SAC is in enforcement mode, Microsoft's app intelligence can block unknown,
  unsigned binaries; if no reputation prediction is available, a valid signature from a CA in the
  Microsoft Trusted Root Program is used as a trust signal. Unsigned Voxen artifacts may therefore
  be blocked by SAC on such systems. SAC is a separate Windows feature from SmartScreen and has no
  per-app bypass; users would need a signed build or a different distribution channel.
- **UAC** may prompt depending on install location; Voxen's NSIS installer is `currentUser`
  per-user, so no administrator rights are normally required.

Signing is **not a guarantee of zero warnings** for a new application. Microsoft documents that
new files signed with a trusted certificate can still show SmartScreen warnings while reputation
builds over time; long-term publisher identity consistency is what accumulates trust.

## 3. Key distinctions

| Concept | Meaning |
|---|---|
| **Authenticode signature validity** | The PE file has a cryptographically valid signature, signed with a certificate chaining to a trusted root, and the file hash matches the signed content (timestamped to remain valid after certificate expiry). |
| **Publisher identity** | The subject/organization in the signing certificate, verified by the certificate authority or Microsoft identity validation. A valid signature proves possession of the key and identity binding, not that the software is safe. |
| **SmartScreen reputation** | Microsoft Defender SmartScreen's reputation checks evaluate downloaded apps, their digital signature/certificate, URLs and file history. Unknown or new files may show warnings even when validly signed; established publisher/file reputation reduces warnings. |
| **File hash reputation** | SmartScreen can associate trust/block decisions with a specific file hash; changing the binary creates a new file hash even if the publisher is the same. |
| **Smart App Control (SAC)** | A Windows 11 integrity/execution-control feature (clean install, supported regions) combining app intelligence with code integrity; enforcement can block unknown unsigned apps/binaries. Signing with a Trusted Root Program CA is a fallback trust signal when app intelligence has no prediction. |

## 4. What users should verify before running the installer

1. Download only from the official repository's GitHub Releases page:
   `https://github.com/HITgyh/Voxen/releases`.
2. Confirm the asset name matches the release version, e.g.
   `Voxen_0.1.1_x64-setup.exe`, and that `SHA256SUMS.txt` is from the same release.
3. Verify SHA-256 locally:

   ```powershell
   Get-FileHash .\Voxen_0.1.1_x64-setup.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   ```

4. Treat the expected “Unknown publisher”/SmartScreen warning as expected for the current unsigned
   beta; do not disable Windows security protections globally. If Smart App Control blocks the
   unsigned build, use a future signed release or a distribution channel supported for that
   environment.
5. Review the bundled third-party notices and the [Privacy and Data Policy](PRIVACY_AND_DATA_POLICY.md).

## 5. Signing options assessment

Based on current Microsoft guidance:

| Option | Cost/availability | SmartScreen / SAC behavior | Fit for Voxen now |
|---|---|---|---|
| **Remain unsigned for early beta** | Free | Expected SmartScreen “unknown publisher” warnings; may be blocked on SAC-enforced clean Windows 11; reputation cannot accumulate as a publisher because there is no consistent signature | Acceptable only for a limited technical/early beta with clear disclosure and SHA-256 verification. Not ideal for broad public adoption. |
| **OD / OV code-signing certificate** (DigiCert, Sectigo, GlobalSign, etc.) | Typically $150–300/year; identity validation; private key on HSM/hardware token since June 2023 | Valid trusted publisher identity; still goes through SmartScreen reputation building for new files/publisher; SAC can use trusted-root signature as fallback | Practical traditional option if project is outside Microsoft Artifact Signing geography/budget constraints or needs a specific CA. Requires purchasing and securely managing a token/HSM; not done in this repo. |
| **Microsoft Artifact Signing** (formerly Trusted Signing) | ~$9.99/month; organizations in USA/Canada/EU/UK; individuals currently USA/Canada only; Microsoft identity validation (business days) | Microsoft's recommended non-Store option; CI/CD friendly with no hardware token; **does not provide instant SmartScreen trust** — reputation builds over consistent releases | Recommended future path for Voxen if owner/eligibility fits; integrates well with GitHub Actions signed releases. Requires Azure account/identity verification and owner decision. |
| **EV code-signing certificate** | ~$400+/year; EV bypassed SmartScreen historically, but **that instant bypass was removed in 2024**; now same reputation model as OV | Same as OV for practical SmartScreen purposes | Not recommended solely for SmartScreen bypass. |
| **Microsoft Store (MSIX)** | Free Store developer account; Store re-signs MSIX; no SmartScreen warnings for Store installs | Store handles signing/trust | Not a drop-in for current Win32 NSIS/Tauri side-load model; requires MSIX packaging (sidecars/native runtime layout, capabilities) and Store policy work. Could be considered later. Existing Win32 MSI/EXE Store submission would still require publisher Authenticode signing. |
| **Self-signed certificate** | Free | Not trusted by public users; SmartScreen/installer strong block unless cert manually trusted | **Not for public distribution**; dev/testing only. Do not generate/commit for release. |

### Recommendation

- **Short term (v0.1.x early beta):** it is technically acceptable to ship unsigned **only** with
  prominent SHA-256 verification instructions, explicit SmartScreen/Smart App Control disclosure,
  and official-release-only download guidance. Do not disable Windows security protections or ask
  users to install self-signed certificates.
- **Before broader public/beta distribution:** sign releases with a real trusted identity.
  Prefer **Microsoft Artifact Signing** if the project owner is eligible and willing to set up
  Azure identity validation (lowest cost, CI-friendly); otherwise use an **OV certificate** from a
  public CA. Keep the same publisher identity across releases so reputation can accumulate; budget
  for initial SmartScreen warnings even after signing. EV is not justified solely for SmartScreen.
- **No action taken here:** no certificate purchased/generated, no publisher identity invented, no
  signing keys/certificates committed, and release workflows remain unsigned. GitHub Release
  signing/updater signing are separate future tasks (automatic application updates are not
  implemented).

## 6. References (official documentation consulted)

- Microsoft Learn — [Code signing options for Windows app developers](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
- Microsoft Learn — [Microsoft Defender SmartScreen](https://learn.microsoft.com/en-us/windows/security/operating-system-security/virus-and-threat-protection/microsoft-defender-smartscreen/)
- Microsoft Learn — [Smart App Control overview](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview)
- Microsoft Learn — [Latest supported Visual C++ Redistributable downloads](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170)
- Microsoft Learn — [Redistribute Visual C++ files](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170)
