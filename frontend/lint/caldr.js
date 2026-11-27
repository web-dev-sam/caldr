// caldr's own lint rules, for review findings no stock rule catches. Loaded by .oxlintrc.json.

/** Foldkit's html attributes that constrain what an input accepts. */
const inputConstraints = new Set([
  'Min',
  'Max',
  'Step',
  'Required',
  'Pattern',
  'Minlength',
  'Maxlength',
])

/** The same attributes by their HTML names, as `h.Attribute`/`h.Prop` take them. */
const constraintNames = new Set(
  [...inputConstraints].map(name => name.toLowerCase()),
)

/** Names a request number goes by: `lastSaveRequest`, `generation`. */
const requestNumber = /(request|generation)$/i

/** The name a property access or destructured key spells, computed string keys included. */
const keyName = (key, isComputed) =>
  !isComputed && key.type === 'Identifier'
    ? key.name
    : key.type === 'Literal' && typeof key.value === 'string'
      ? key.value
      : undefined

const nameOf = node =>
  node.type === 'Identifier'
    ? node.name
    : node.type === 'MemberExpression'
      ? keyName(node.property, node.computed)
      : undefined

const isOne = node => node.type === 'Literal' && node.value === 1

const isRequestNumber = node => requestNumber.test(nameOf(node) ?? '')

const constraintMessage = name =>
  `\`${name}\` makes the input re-validate a rule Rust owns, and can block a save Rust would take. Send the text; show Rust's refusal. (On a <progress>, <meter> or slider it only shapes the display: allow it with \`// oxlint-disable-next-line caldr/no-input-constraints\` and why.)`

const noInputConstraints = {
  meta: { type: 'problem' },
  create: context => ({
    MemberExpression: node => {
      const name = keyName(node.property, node.computed)
      if (name !== undefined && inputConstraints.has(name)) {
        context.report({ node, message: constraintMessage(name) })
      }
    },
    VariableDeclarator: node => {
      if (node.id.type !== 'ObjectPattern') return
      for (const property of node.id.properties) {
        const name =
          property.type === 'Property'
            ? keyName(property.key, property.computed)
            : undefined
        if (name !== undefined && inputConstraints.has(name)) {
          context.report({ node: property, message: constraintMessage(name) })
        }
      }
    },
    CallExpression: node => {
      const [first] = node.arguments
      const name = nameOf(node.callee)
      if (
        (name === 'Attribute' || name === 'Prop') &&
        first?.type === 'Literal' &&
        typeof first.value === 'string' &&
        constraintNames.has(first.value.toLowerCase())
      ) {
        context.report({ node, message: constraintMessage(first.value) })
      }
    },
  }),
}

const counterMessage =
  'A hand-written request counter: use `LatestRequest.next` and `LatestRequest.isLatest` from src/domain/latestRequest.ts.'

const noHandRolledRequestCounter = {
  meta: { type: 'problem' },
  create: context => ({
    BinaryExpression: node => {
      if (
        node.operator === '+' &&
        ((isOne(node.right) && isRequestNumber(node.left)) ||
          (isOne(node.left) && isRequestNumber(node.right)))
      ) {
        context.report({ node, message: counterMessage })
      }
    },
    AssignmentExpression: node => {
      if (node.operator === '+=' && isRequestNumber(node.left)) {
        context.report({ node, message: counterMessage })
      }
    },
    UpdateExpression: node => {
      if (isRequestNumber(node.argument)) {
        context.report({ node, message: counterMessage })
      }
    },
    CallExpression: node => {
      const [first] = node.arguments
      if (
        nameOf(node.callee) === 'increment' &&
        first !== undefined &&
        isRequestNumber(first)
      ) {
        context.report({ node, message: counterMessage })
      }
    },
  }),
}

export default {
  meta: { name: 'caldr' },
  rules: {
    'no-input-constraints': noInputConstraints,
    'no-hand-rolled-request-counter': noHandRolledRequestCounter,
  },
}
