## Summary / 改动概述
<!-- Explain what changed and why / 说明本次改动内容与原因 -->

## Related Issue / 关联 Issue
<!-- Closes #... -->

## Test & Verification / 测试与验证
- [ ] `./scripts/check_all.sh` passed (or specify subset run below)
- [ ] `python3 python/render_progress.py --check` passed (if `status.json` changed)
- [ ] Bilingual documentation updated (`*.md` and `*.en.md`, separate files)
- [ ] All modified/new text files use LF (`\n`) line endings
- [ ] No restricted files committed (`out/`, `logs/`, `*.iq`, `cal/*.json`, secrets)

```text
Paste concise test summary here
```

## RF Safety Confirmation (if applicable) / 射频安全确认（如涉及硬件实测）
- [ ] No unshielded over-the-air radiation (shielded box or ≥40 dB conducted attenuation + DC Block)
- [ ] Default remains `--dry-run`; TX stopped and `NO_TX` confirmed after testing
