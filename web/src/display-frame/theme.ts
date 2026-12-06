import type { Appearance } from './protocol';

/** All methods used after author script starts are captured before its first render. */
export function themeRenderer(window:Window & typeof globalThis) {
  const apply=Reflect.apply.bind(Reflect), keys=Object.keys, create=Object.create, define=Object.defineProperty, freeze=Object.freeze;
  const root=window.document.documentElement;
  const createElement=window.document.createElement.bind(window.document);
  const setAttribute=window.Element.prototype.setAttribute;
  const setProperty=window.CSSStyleDeclaration.prototype.setProperty;
  const removeProperty=window.CSSStyleDeclaration.prototype.removeProperty;
  const styleGetter=Object.getOwnPropertyDescriptor(window.HTMLElement.prototype,'style')!.get!;
  const textSetter=Object.getOwnPropertyDescriptor(window.Node.prototype,'textContent')!.set!;
  const append=window.Node.prototype.appendChild;
  const style=apply(styleGetter,root,[]) as CSSStyleDeclaration;
  const button=createElement('style'),scrollbar=createElement('style');
  apply(append,window.document.head,[button]);apply(append,window.document.head,[scrollbar]);
  let previous:string[]=[];
  let snapshot:Readonly<{dark:boolean;vars:Readonly<Record<string,string>>;buttonTheme:Appearance['buttonTheme']}> = freeze({dark:false,vars:freeze(create(null)),buttonTheme:'none'});
  return {
    apply(value:Appearance) {
      for(let i=0;i<previous.length;i++) apply(removeProperty,style,[previous[i]]);
      apply(setAttribute,root,['data-dark',value.dark?'1':'0']);
      apply(setAttribute,root,['data-button-theme',value.buttonTheme]);
      const names=keys(value.vars), vars:Record<string,string>=create(null);
      for(let i=0;i<names.length;i++) {
        const name=names[i]!,v=value.vars[name]!;
        apply(setProperty,style,[name,v]);
        define(vars,name,{value:v,enumerable:true,writable:false,configurable:false});
      }
      previous=names;
      apply(textSetter,button,[value.buttonCss]);apply(textSetter,scrollbar,[value.scrollbarCss]);
      const next=create(null);
      define(next,'dark',{value:value.dark,enumerable:true});define(next,'vars',{value:freeze(vars),enumerable:true});
      define(next,'buttonTheme',{value:value.buttonTheme,enumerable:true});snapshot=freeze(next);
    },
    snapshot(){return snapshot;},
  };
}
