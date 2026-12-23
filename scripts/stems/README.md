# SCNet for Jap Studio

Run `python3 scripts/stems/install_scnet.py` once. The installer uses the Python standard library and downloads the 12.9 MB INT8 model. It checks the size and SHA-256 before replacing the model in your user data directory. To install without a network connection, pass `--from-file /path/to/scnet.int8.onnx`. To point Jap directly at a verified copy, set `JAP_SCNET_MODEL` to its full path before launching.

Inference runs locally with Tract on a background worker. There is no Python process during separation. The native code reads stereo audio at 44.1 kHz, runs overlapping 11-second windows and returns the four estimates at the source rate. The host needs libsoxr to convert other sample rates. Stem estimates can contain leakage and may leave a residual when summed. Keep the original clip.

## Source and credit

- [SCNet](https://github.com/starrytong/SCNet) by Weinan Tong and colleagues, ICASSP 2024. The [authors confirmed the MIT terms for the weights](https://github.com/starrytong/SCNet/issues/35#issuecomment-4999873539). See [the model license](SCNet-LICENSE.txt).
- [The compact ONNX export](https://huggingface.co/square-zero-labs/scnet/tree/af9bf78fdf676109a67211b32a3b54a1069acd40) by audiojs uses the MUSDB18-HQ checkpoint distributed by [Music Source Separation Training](https://github.com/ZFTurbo/Music-Source-Separation-Training). The [model card](https://huggingface.co/square-zero-labs/scnet) describes the training data and evaluation. The installer fetches the weights separately.
- The SHA-256 of `scnet.int8.onnx` is `98228931494151762a1c4ab1ec7899a894b1f81fd4a509921a9d2f9bacc50845`.
