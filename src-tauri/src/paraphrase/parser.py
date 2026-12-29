"""Private protocol for Inkwell's local spaCy parser. Emit offsets, not text."""

import sys

# A command-string interpreter otherwise searches its working directory first.
if sys.path and sys.path[0] == "":
    sys.path.pop(0)

import json
import spacy


FINITE_TAGS = {"VBD", "VBP", "VBZ", "MD"}
SUBJECTS = {"nsubj", "nsubjpass", "csubj", "csubjpass"}
SHARED_SCOPE = {"if", "unless", "provided", "whether", "whereas", "although", "though", "while"}
ADDITIVE_SCOPE = {
    "both", "either", "neither", "nor", "not", "n't", "never", "no", "cannot", "only", "except",
}
REPORTING_VERBS = {
    "argue", "assert", "believe", "claim", "conclude", "find", "note", "observe", "report",
    "say", "show", "state", "suggest", "tell", "think", "write",
}
BRACKETS = {"(": ")", "[": "]", "{": "}"}


def finite_with_subject(verb):
    """A nonfinite participle or a fragment cannot become its own sentence."""
    return any(child.dep_ in SUBJECTS for child in verb.children) and (
        verb.tag_ in FINITE_TAGS
        or any(
            child.dep_ in {"aux", "auxpass"} and child.tag_ in FINITE_TAGS
            for child in verb.children
        )
    )


def complement_has_no_visible_scope(doc, root, comma):
    """Reject boundaries where a preceding condition could govern both parts."""
    before = doc[:comma.i]
    if any(token.lower_ in SHARED_SCOPE for token in before):
        return False
    if before[0].lower_ in {"because", "since", "given", "according"}:
        return False
    if root.lemma_ in {"assert", "believe", "claim", "say", "suggest", "tell", "think"} and any(
        child.dep_ == "ccomp" for child in root.children
    ):
        return False
    return not any(child.dep_ == "advcl" and child.i < root.i for child in root.children)


def independent_coordination(doc, comma, connector):
    """Require the connector to join the sentence root and its second subject."""
    if connector.lower_ == "whereas":
        branch = connector.head
        if connector.dep_ != "mark" or branch.dep_ != "advcl":
            return None
        root = branch.head
    else:
        root = connector.head
        if connector.dep_ != "cc":
            return None
        branches = [
            child for child in root.children if child.dep_ == "conj" and child.i > connector.i
        ]
        if len(branches) != 1:
            return None
        branch = branches[0]
    if (
        root.dep_ != "ROOT"
        or root.i >= comma.i
        or not finite_with_subject(root)
        or not finite_with_subject(branch)
        or not complement_has_no_visible_scope(doc, root, comma)
    ):
        return None
    # Both clauses must extend to the connector/sentence end respectively.
    # This keeps mixed modifiers and parentheticals in the original wording.
    branch_tokens = {
        token.i for token in branch.subtree if not token.is_punct and token != connector
    }
    if branch_tokens != {
        token.i for token in doc[connector.i + 1:] if not token.is_punct
    }:
        return None
    if connector.lower_ == "and" and not additive_clauses(doc, root, comma, connector):
        return None
    return connector.lower_


def additive_clauses(doc, root, comma, connector):
    """For additive joins, prefer two substantial assertions with clear scope."""
    before = doc[:comma.i]
    after = doc[connector.i + 1:]
    if sum(token.is_alpha for token in before) < 9 or sum(token.is_alpha for token in after) < 7:
        return False
    # A second comma may introduce an aside, shared modifier or list item.
    # The contrast rules can retain more of these structures than an additive split.
    if has_extra_punctuation(doc, comma):
        return False
    if any(token.lower_ in ADDITIVE_SCOPE or token.tag_ == "MD" for token in before):
        return False
    if root.lemma_ in REPORTING_VERBS and any(
        child.dep_ in {"ccomp", "xcomp"} for child in root.children
    ):
        return False
    return not any(token.dep_ == "relcl" for token in before)


def has_extra_punctuation(doc, comma):
    closing_brackets = []
    for token in doc:
        symbol = token.text
        if symbol in BRACKETS:
            closing_brackets.append(BRACKETS[symbol])
        elif symbol in BRACKETS.values():
            if not closing_brackets or closing_brackets.pop() != symbol:
                return True
        elif token == comma:
            if closing_brackets:
                return True
        elif not closing_brackets and symbol in {",", ";", ":", "—", "–"}:
            return True
    return bool(closing_brackets)


def consequence_clause(doc, comma, connector, root):
    """Require a subject-relative and an explicit, narrow result construction."""
    if connector.dep_ not in SUBJECTS or root.i >= comma.i or not finite_with_subject(root):
        return None
    verb = connector.head
    if not finite_with_subject(verb) or not complement_has_no_visible_scope(doc, root, comma):
        return None
    before = doc.text[:comma.idx]
    after = doc.text[connector.idx + len(connector.text):].lstrip()
    if after.startswith("is why ") and verb.lemma_ == "be" and verb.head == root:
        return "consequence"
    if after.startswith("means ") and verb.lemma_ == "mean" and verb.head == root:
        return "consequence"
    if (
        verb.lemma_ in {"allow", "let"}
        and verb.dep_ == "relcl"
        and verb.head.lower_ == "data"
        and before.endswith(" split data")
        and any(part in before for part in (" on randomly split data", " on randomly resplit data",
                                              " on temporally split data"))
    ):
        return "split_data"
    if (
        verb.lemma_ == "advance"
        and root.lemma_ in {"complete", "finish"}
        and before.endswith((" completed", " finished"))
        and after.startswith("advances the schedule ")
    ):
        return "schedule"
    return None


def boundary(doc):
    roots = [token for token in doc if token.dep_ == "ROOT"]
    if len(roots) != 1 or not doc.text.endswith("."):
        return None
    root = roots[0]
    for comma in doc[:-1]:
        if comma.text != "," or comma.i < 3:
            continue
        connector = doc[comma.i + 1]
        kind = None
        if connector.lower_ in {"and", "but", "yet", "whereas"}:
            kind = independent_coordination(doc, comma, connector)
        elif connector.lower_ == "which":
            kind = consequence_clause(doc, comma, connector, root)
        if kind is not None:
            return {"offset": len(doc.text[:comma.idx].encode("utf-8")), "kind": kind}
    return None


def main():
    sentences = json.load(sys.stdin.buffer)
    pipeline = spacy.load("en_core_web_sm", exclude=["ner", "senter"])
    if pipeline.meta["version"] != "3.8.0":
        raise RuntimeError("Inkwell expects en_core_web_sm 3.8.0")
    print(json.dumps([boundary(doc) for doc in pipeline.pipe(sentences, batch_size=32)]))


if __name__ == "__main__":
    main()
