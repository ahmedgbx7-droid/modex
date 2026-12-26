"use strict";
// Android armv7 shim: no native binding exists; dsh is started with --expose-internals instead.
const requireBuiltin = (id) => require(id);
const isAllowedInternalId = () => true;
const getBindingInfo = () => ({ backend: "expose-internals" });
module.exports = { requireBuiltin, isAllowedInternalId, getBindingInfo };
module.exports.default = module.exports;
