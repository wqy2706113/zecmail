/* Cipher format v1. AES-GCM authenticates the vault identifier and fixed KDF
   parameters. The salt and IV are generated independently, and each rewrite
   receives a fresh random IV. The non-exportable key lives only in the worker. */
'use strict';
const Vault=(()=>{
  const iterations=600000,format='ZecMail-private-v1',encoder=new TextEncoder(),decoder=new TextDecoder('utf-8',{fatal:true});
  const rand=n=>crypto.getRandomValues(new Uint8Array(n));
  const encode=b=>{
    let raw='';
    for(let i=0;i<b.length;i+=8192)raw+=String.fromCharCode(...b.subarray(i,i+8192));
    return btoa(raw);
  };
  const decode=str=>Uint8Array.from(atob(str),ch=>ch.charCodeAt(0));
  const aad=(id,salt)=>encoder.encode(JSON.stringify([format,id,salt,'PBKDF2-SHA256',iterations,'AES-GCM-256']));
  function validate(r) {
    if(!r||r.format!==format||r.iterations!==iterations||typeof r.id!=='string'||!/^[a-f0-9]{32}$/.test(r.id)||
      typeof r.salt!=='string'||r.salt.length!==24||typeof r.iv!=='string'||r.iv.length!==16||
      typeof r.ciphertext!=='string'||r.ciphertext.length<24||r.ciphertext.length>128*1024*1024||
      decode(r.salt).length!==16||decode(r.iv).length!==12)throw Error('VAULT');
  }
  async function derive(bytes,salt) {
    if(!(bytes instanceof Uint8Array)||!bytes.length||bytes.length>4096) throw Error('PASSWORD');
    try{
      const key=await crypto.subtle.importKey('raw',bytes,'PBKDF2',false,['deriveKey']);
      return await crypto.subtle.deriveKey({name:'PBKDF2',hash:'SHA-256',salt:decode(salt),iterations},
        key,{name:'AES-GCM',length:256},false,['encrypt','decrypt']);
    } finally{bytes.fill(0);}
  }
  async function create(password) {
    const id=Array.from(rand(16),n=>n.toString(16).padStart(2,'0')).join(''),salt=encode(rand(16));
    return {id,salt,key:await derive(password,salt),revision:null};
  }
  async function seal(session,data) {
    const {id,salt,key}=session,iv=rand(12);
    if(typeof data!=='string'||!data.length)throw Error('VAULT');
    const bytes=encoder.encode(data);
    try {
      const ciphertext=encode(new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:aad(id,salt)},key,bytes)));
      const record={id,format,salt,iterations,iv:encode(iv),ciphertext};validate(record);return record;
    } finally{bytes.fill(0);}
  }
  async function open(password,record) {
    let plaintext;
    try {
      validate(record);
      const {id,salt,iv,ciphertext}=record,key=await derive(password,salt);
      plaintext=new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM',iv:decode(iv),additionalData:aad(id,salt)},key,decode(ciphertext)));
      return {session:{id,key,salt,revision:iv},data:decoder.decode(plaintext)};
    } catch(_){throw Error('VAULT');}
    finally{password?.fill?.(0);plaintext?.fill(0);}
  }
  return Object.freeze({create,seal,open});
})();
