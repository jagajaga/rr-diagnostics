#!/bin/bash
set -eu
cd "$(dirname "$0")/gm"
clang -O2 -Wall -arch arm64 -dynamiclib -o libj2534_mongoose.so mongoose.c -framework IOKit -framework CoreFoundation
arch -arm64 /usr/bin/python3 test_fake.py
