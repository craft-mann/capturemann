# Embedding model for "Ask your recordings" (0.4.1 N5), Dec 18, 2026

- **Verdict: PARTIAL** (a small English proxy; Vietnamese not measured). Decision: **bge-m3, Q8_0** (`ggml-org/bge-m3-Q8_0-GGUF`, MIT, 634,553,760 bytes, SHA-256 `aa473d51f451a22f0fcf39ba3330c14bed38a385712b1113440f69df4047a173`, commit `9eba04c5d75ba5a1595e45de734d36bef4e5cb98`).
- **Candidates (licence read from the model card on Dec 18):** bge-m3 Q8_0 (MIT, 568 M parameters, 8192-token context, 100+ languages including Vietnamese); Qwen3-Embedding-0.6B Q8_0 (Apache-2.0, 639,150,592 bytes, SHA-256 `06507c7b…c3e439`, commit `370f27d7…`). Not considered: EmbeddingGemma (Gemma terms, not Apache-2.0 or MIT; the catalogue rule allows only those two).
- **Machine:** Apple M4 Pro, the bundled `llama-server` 0.7.0 (`--embedding`, bge: pooling `cls`, Qwen: `last`), nothing else heavy running. Both files downloaded to the scratchpad; checksums match the Hugging Face pointers; deleted after the run.
- **Test (a proxy, not real questions):** reference transcripts of four AMI meetings and four PriMock consultations are cut into chunks of about 90 words; one line of 8 or more words is taken out of a chunk and used as the query; the question is whether the chunk it came from ranks first among 71 chunks. Vietnamese: the same on `vi_fleurs` and `vi_mix` (60-word chunks, 22 queries).

| Model | English recall@1 | recall@3 | MRR | embedding time for 71 chunks + 69 queries |
| --- | --- | --- | --- | --- |
| bge-m3 Q8_0 | 0.333 | 0.493 | 0.471 | 1.8 s |
| Qwen3-Embedding-0.6B Q8_0 (no instruction prefix) | 0.275 | 0.464 | 0.423 | 1.8 s |

The numbers are low on purpose of the test: the AMI meetings are all about one remote control and the consultations share their topic, so many chunks are close. The Vietnamese rows (recall@1 0.0 for both) say nothing: `vi_fleurs` lines are unrelated sentences, so a held-out line has no matching chunk. **Not measured:** Vietnamese retrieval, real questions with paraphrases, Qwen with its instruction prefix, a quantised bge below Q8_0.

Reason for bge-m3: better on the English proxy at the same speed, MIT, a longer context, and the best-known multilingual coverage of the two. Memory: about 0.7 GB while embedding; it runs in its own `llama-server` process (`--embedding`), started only when a question is asked or the index is built, never while idle.
