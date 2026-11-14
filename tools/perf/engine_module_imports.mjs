// Absolute entry paths bind the measured loader to the artifacts in its manifest.
export function moduleImports(serverPackage, artifacts) {
  const entry = name => JSON.stringify(artifacts[name].resolvedEntry);
  return `const require=createRequire(${JSON.stringify(serverPackage)});
const {Terminal}=require(${entry('@xterm/headless')});
const {SerializeAddon}=require(${entry('@xterm/addon-serialize')});
const unicode11Entry=${entry('@xterm/addon-unicode11')};`;
}
