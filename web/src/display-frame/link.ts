/** Only absolute web links without embedded credentials are eligible. */
export function externalDisplayLink(raw:string):string|null {
 if(raw.length>2048||!/^https?:\/\//i.test(raw))return null;
 try {const value=new URL(raw);return (value.protocol==='http:'||value.protocol==='https:')&&!value.username&&!value.password?value.href:null;}catch{return null;}
}
