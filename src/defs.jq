# jq behaviour where jaq differs. Later definitions shadow jaq's.

# jq: `input` with nothing left is an error, not empty.
def input: label $out | (first(inputs) | ., break $out), error("No more inputs");
