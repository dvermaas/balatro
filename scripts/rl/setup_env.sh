#!/bin/bash
# The RL scripts' Python (torch CPU, numpy, scipy) in ~/rlvenv, from conda-forge: ~30 s, 1.8 GB.
set -e
T=$(mktemp -d)
curl -sSf -m 120 -o "$T/mm.tar.bz2" https://conda.anaconda.org/conda-forge/linux-64/micromamba-2.10.0-0.tar.bz2
python3 -c "import tarfile, sys; tarfile.open(sys.argv[1]).extract('bin/micromamba', sys.argv[2], filter='data')" "$T/mm.tar.bz2" "$T"
MAMBA_ROOT_PREFIX=${MAMBA_ROOT_PREFIX:-$HOME/mamba} "$T/bin/micromamba" create -y -q -p "$HOME/rlvenv" -c conda-forge \
  --override-channels python=3.12 "pytorch=*=cpu_mkl*" numpy scipy
rm -rf "$T"
"$HOME/rlvenv/bin/python" -c "import torch, numpy, scipy; print('torch', torch.__version__, 'threads', torch.get_num_threads())"
