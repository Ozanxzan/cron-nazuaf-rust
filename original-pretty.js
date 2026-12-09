
(function(){
const app=document.getElementById('app');
let me=null,jobs=[],page='jobs',editing=null;

const $=s=>document.querySelector(s);

function esc(s){return String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;
','<':'&lt;
','>':'&gt;
','"':'&quot;
',"'":'&#39;
'}[c]));
}
function fmt(ms){if(!ms)return '—';
try{return new Intl.DateTimeFormat('id-ID',{dateStyle:'medium',timeStyle:'short'}).format(new Date(ms));
}catch(e){return new Date(ms).toLocaleString();
}}
function scheduleText(raw){let s=raw;
try{s=typeof raw==='string'?JSON.parse(raw):raw;
}catch(e){return 'Jadwal tidak terbaca';
}if(s.type==='interval'){if(s.minutes<60)return 'Setiap '+s.minutes+' menit';
if(s.minutes%60===0)return 'Setiap '+(s.minutes/60)+' jam';
return 'Setiap '+s.minutes+' menit';
}if(s.type==='daily')return 'Setiap hari, '+s.time+' ('+s.timezone+')';
if(s.type==='weekly')return 'Setiap '+(['Minggu','Senin','Selasa','Rabu','Kamis','Jumat','Sabtu'][s.weekday])+', '+s.time+' ('+s.timezone+')';
if(s.type==='monthly')return 'Tanggal '+s.day+' tiap bulan, '+s.time+' ('+s.timezone+')';
if(s.type==='yearly')return 'Setiap '+s.day+'/'+s.month+', '+s.time+' ('+s.timezone+')';
if(s.type==='custom')return 'Cron: '+s.cron+' (UTC)';
return 'Jadwal';
}
async function api(path,opt){opt=opt||{};
const r=await fetch('/api'+path,{method:opt.method||'GET',headers:Object.assign({'Content-Type':'application/json'},opt.headers||{}),body:opt.body?JSON.stringify(opt.body):undefined,credentials:'same-origin'});
let d={};
try{d=await r.json();
}catch(e){}if(!r.ok)throw new Error(d.error||'Permintaan gagal ('+r.status+')');
return d;
}
function toast(s){const t=$('#toast');
t.textContent=s;
t.classList.remove('hidden');
clearTimeout(window.__toastTimer);
window.__toastTimer=setTimeout(()=>t.classList.add('hidden'),2800);
}
function showAuth(mode,resetToken){
  const register=mode==='register',forgot=mode==='forgot',reset=mode==='reset';

  const title=register?'Buat akun gratis':forgot?'Lupa password':reset?'Atur ulang password':'Selamat datang kembali';

  const subtitle=register?'Daftar untuk mulai menjadwalkan URL.':forgot?'Masukkan email akun Cron Nazuaf.':reset?'Buat password baru untuk akunmu.':'Masuk untuk mengelola cron job.';

  let fields='';

  if(register)fields+='<div class="field"><label>Nama</label><input name="name" maxlength="50" required autocomplete="name" placeholder="Nama pengguna"></div>';

  if(forgot)fields+='<div class="field"><label>Email</label><input name="email" type="email" required autocomplete="email" placeholder="nama@email.com"></div>';

  else if(reset)fields+='<div class="field"><label>Password baru</label><input name="newPassword" type="password" minlength="10" maxlength="100" required autocomplete="new-password" placeholder="Minimal 10 karakter"></div><div class="field"><label>Konfirmasi password baru</label><input name="confirmPassword" type="password" minlength="10" maxlength="100" required autocomplete="new-password" placeholder="Ulangi password baru"></div>';

  else fields+='<div class="field"><label>Email</label><input name="email" type="email" required autocomplete="email" placeholder="nama@email.com"></div><div class="field"><label>Password</label><input name="password" type="password" minlength="10" maxlength="100" required autocomplete="'+(register?'new-password':'current-password')+'" placeholder="Minimal 10 karakter"></div>';

  const submit=forgot?'Kirim tautan reset':reset?'Simpan password':register?'Daftar':'Masuk';

  const switchLine=register?'<p class="switchauth">Sudah punya akun? <button class="linkbtn" id="switch" type="button">Masuk</button></p>':forgot||reset?'<p class="switchauth"><button class="linkbtn" id="back" type="button">Kembali ke masuk</button></p>':'<p class="switchauth"><button class="linkbtn" id="forgot" type="button">Lupa password?</button><br>Belum punya akun? <button class="linkbtn" id="switch" type="button">Daftar sekarang</button></p>';

  app.innerHTML='<div class="authwrap"><section class="authcard"><div class="authlogo">CRON.NAZUAF.COM</div><h1>'+title+'</h1><p class="sub">'+subtitle+'</p><form id="authform">'+fields+'<div id="autherror" class="error"></div><div id="authnotice" class="notice hidden" role="status" aria-live="polite"></div><button class="btn wide" type="submit">'+submit+'</button></form>'+switchLine+'<p class="notice">Gunakan email aktif agar mudah menerima informasi akun. Password disimpan dalam bentuk hash, bukan teks biasa.</p></section><div class="footer">© 2026 Nazuaf · Layanan cron job sederhana</div></div>';

  if($('#switch'))$('#switch').onclick=()=>showAuth(register?'login':'register');

  if($('#forgot'))$('#forgot').onclick=()=>showAuth('forgot');

  if($('#back'))$('#back').onclick=()=>{history.replaceState(null,'',location.pathname);
showAuth('login');
};

  $('#authform').onsubmit=async e=>{
    e.preventDefault();

    const f=new FormData(e.currentTarget),btn=e.currentTarget.querySelector('button[type=submit]');

    btn.disabled=true;
btn.textContent='Memproses…';
$('#autherror').textContent='';

    try{
      if(forgot){
        const d=await api('/auth/forgot',{method:'POST',body:{email:f.get('email')}});

        $('#authnotice').textContent=d.message;
$('#authnotice').classList.remove('hidden');

      }else if(reset){
        const newPassword=String(f.get('newPassword')||''),confirmPassword=String(f.get('confirmPassword')||'');

        if(newPassword!==confirmPassword)throw new Error('Konfirmasi password baru tidak cocok.');

        await api('/auth/reset',{method:'POST',body:{token:String(resetToken||''),newPassword,confirmPassword}});

        history.replaceState(null,'',location.pathname);
showAuth('login');

        $('#authnotice').textContent='Password berhasil diubah. Silakan masuk dengan password baru.';
$('#authnotice').classList.remove('hidden');

        return;

      }else{
        const b={email:f.get('email'),password:f.get('password')};
if(register)b.name=f.get('name');

        await api(register?'/auth/register':'/auth/login',{method:'POST',body:b});
await boot();
return;

      }
    }catch(err){$('#autherror').textContent=err.message;
}
    finally{if($('#authform')){const current=$('#authform').querySelector('button[type=submit]');
if(current){current.disabled=false;
current.textContent=submit;
}}}
  };

}
function render(){if(!me){showAuth('login');
return;
}const active=jobs.filter(j=>j.enabled).length;
app.innerHTML='<div class="wrap"><div class="dashhead"><div><h1>Dashboard</h1><p>Halo, '+esc(me.name)+' — kelola jadwal otomatis.</p></div><button class="btn secondary" id="logout">Keluar</button></div><nav class="nav"><button data-page="jobs" class="'+(page==='jobs'?'active':'')+'">Cron jobs</button><button data-page="history" class="'+(page==='history'?'active':'')+'">Riwayat eksekusi</button><button data-page="account" class="'+(page==='account'?'active':'')+'">Akun</button></nav>'+(page==='jobs'?'<div class="stats"><div class="stat"><label>Total job</label><strong>'+jobs.length+'</strong></div><div class="stat"><label>Aktif</label><strong>'+active+'</strong></div><div class="stat"><label>Nonaktif</label><strong>'+(jobs.length-active)+'</strong></div></div><section class="panel"><div class="paneltop"><div><h2>Daftar cron job</h2><div class="hint">URL akan dipanggil otomatis sesuai jadwal.</div></div><button class="btn" id="addjob">+ Buat cron job</button></div><div id="joblist" class="joblist">'+(jobs.length?jobs.map(jobHtml).join(''):'<div class="empty"><strong>Belum ada cron job</strong>Buat job pertama untuk mulai menjalankan URL otomatis.</div>')+'</div></section>':page==='history'?'<section class="panel"><div class="paneltop"><div><h2>Riwayat eksekusi</h2><div class="hint">Menampilkan hingga 100 eksekusi terakhir yang disimpan.</div></div><button class="btn secondary small" id="refresh">Muat ulang</button></div><div id="historybox" class="muted">Memuat riwayat…</div></section>':'<section class="panel"><h2>Informasi akun</h2><div class="accountline"><div><strong>'+esc(me.name)+'</strong><div class="muted">'+esc(me.email)+'</div><div class="hint">Akun dibuat '+fmt(me.created_at)+'</div></div><span class="pill on">Aktif</span></div><p class="hint" style="margin-top:18px">Akun tidak memerlukan verifikasi email. Jangan gunakan password yang sama dengan akun penting lainnya.</p><div style="display:flex;
gap:11px;
align-items:flex-start;
margin-top:14px;
padding:13px 14px;
border:1px solid #f2ddd3;
border-radius:12px;
background:#fff8f4"><span aria-hidden="true" style="font-size:18px;
line-height:1.4">🛡️</span><div><div style="font-size:13px;
font-weight:750;
color:#8f351c;
margin-bottom:3px">Proteksi Kata Sandi</div><div class="hint" style="line-height:1.65">Kata sandi diproses menjadi hash menggunakan Salt acak dan PBKDF2-HMAC-SHA-256 dengan 100.000 iterasi. Kata sandi asli tidak disimpan dalam bentuk teks biasa.</div></div></div></section><section class="panel"><div class="paneltop"><div><h2>Pengelolaan akun</h2><div class="hint">Kelola keamanan dan status akun Cron Nazuaf.</div></div></div><div style="display:grid;
grid-template-columns:repeat(auto-fit,minmax(240px,1fr));
gap:12px"><div style="border:1px solid var(--line);
border-radius:12px;
padding:15px"><div style="font-weight:750;
margin-bottom:4px">Ganti Email</div><div class="hint" style="margin-bottom:12px">Gunakan email aktif. Ini berguna jika Anda lupa password.</div><button type="button" class="btn secondary small" id="showemail">Ganti Email</button><form id="emailform" class="hidden" style="margin-top:12px"><div class="field"><label>Password saat ini</label><input name="currentPassword" type="password" autocomplete="current-password" maxlength="100" required></div><div class="field"><label>Email baru</label><input name="newEmail" type="email" autocomplete="email" maxlength="200" required placeholder="nama@email.com"></div><div id="emailerror" class="error"></div><button class="btn wide" type="submit">Simpan Email</button></form></div><div style="border:1px solid var(--line);
border-radius:12px;
padding:15px"><div style="font-weight:750;
margin-bottom:4px">Ganti Sandi</div><div class="hint" style="margin-bottom:12px">Perbarui kata sandi dan akhiri sesi di perangkat lain.</div><button type="button" class="btn secondary small" id="showpassword">Ganti Sandi</button><form id="passwordform" class="hidden" style="margin-top:12px"><div class="field"><label>Password saat ini</label><input name="currentPassword" type="password" autocomplete="current-password" maxlength="100" required></div><div class="field"><label>Password baru</label><input name="newPassword" type="password" autocomplete="new-password" minlength="10" maxlength="100" required placeholder="Minimal 10 karakter"></div><div class="field"><label>Konfirmasi password baru</label><input name="confirmPassword" type="password" autocomplete="new-password" minlength="10" maxlength="100" required placeholder="Ulangi password baru"></div><div id="passworderror" class="error"></div><button class="btn wide" type="submit">Simpan Kata Sandi</button></form></div><div style="border:1px solid #efcaca;
border-radius:12px;
padding:15px;
background:#fffafa"><div style="font-weight:750;
color:#ae3535;
margin-bottom:4px">Hapus Akun</div><div class="hint" style="margin-bottom:12px">Hapus akun, seluruh cron jobs, dan riwayat eksekusinya secara permanen. Tindakan ini tidak dapat dibatalkan.</div><button type="button" class="btn danger small" id="showdelete">Hapus Akun</button><form id="deleteform" class="hidden" style="margin-top:12px"><div class="field"><label>Password saat ini</label><input name="currentPassword" type="password" autocomplete="current-password" maxlength="100" required></div><div class="field"><label>Ketik HAPUS AKUN untuk konfirmasi</label><input name="confirmation" type="text" autocomplete="off" maxlength="10" required placeholder="HAPUS AKUN"></div><div id="deleteerror" class="error"></div><button class="btn danger wide" type="submit">Hapus Akun Permanen</button></form></div></div></section>')+'<div class="footer">Cron Nazuaf · Powered by Cloudflare Workers & D1</div></div>';

$('#logout').onclick=async()=>{try{await api('/auth/logout',{method:'POST',body:{}});
}catch(e){}me=null;
jobs=[];
showAuth('login');
};
document.querySelectorAll('[data-page]').forEach(b=>b.onclick=()=>{page=b.dataset.page;
render();
if(page==='history')loadHistory();
});
if(page==='jobs'){$('#addjob').onclick=()=>openJob();
document.querySelectorAll('[data-action]').forEach(b=>b.onclick=()=>jobAction(b.dataset.action,b.dataset.id));
}if(page==='history'){$('#refresh').onclick=loadHistory;
loadHistory();
}if(page==='account'){$('#showpassword').onclick=()=>$('#passwordform').classList.toggle('hidden');
$('#showemail').onclick=()=>$('#emailform').classList.toggle('hidden');
$('#emailform').onsubmit=async e=>{e.preventDefault();
const form=e.currentTarget,f=new FormData(form),currentPassword=String(f.get('currentPassword')||''),newEmail=String(f.get('newEmail')||'').trim();
const btn=form.querySelector('button[type=submit]');
btn.disabled=true;
btn.textContent='Menyimpan…';
$('#emailerror').textContent='';
try{const d=await api('/account/email',{method:'POST',body:{currentPassword,newEmail}});
me.email=d.email;
toast('Email berhasil diperbarui.');
render();
}catch(err){$('#emailerror').textContent=err.message;
}finally{const current=$('#emailform')&&$('#emailform').querySelector('button[type=submit]');
if(current){current.disabled=false;
current.textContent='Simpan Email';
}}};
$('#showdelete').onclick=()=>$('#deleteform').classList.toggle('hidden');
$('#passwordform').onsubmit=async e=>{e.preventDefault();
const form=e.currentTarget;
const f=new FormData(form),currentPassword=String(f.get('currentPassword')||''),newPassword=String(f.get('newPassword')||''),confirmPassword=String(f.get('confirmPassword')||'');
if(newPassword!==confirmPassword){$('#passworderror').textContent='Konfirmasi password baru tidak cocok.';
return;
}const btn=form.querySelector('button[type=submit]');
btn.disabled=true;
btn.textContent='Menyimpan…';
$('#passworderror').textContent='';
try{await api('/account/password',{method:'POST',body:{currentPassword,newPassword,confirmPassword}});
form.reset();
form.classList.add('hidden');
let notice=form.parentElement.querySelector('#passwordsuccess');
if(!notice){notice=document.createElement('div');
notice.id='passwordsuccess';
notice.setAttribute('role','status');
notice.setAttribute('aria-live','polite');
notice.style.cssText='margin-top:12px;
padding:11px 13px;
border:1px solid #b8e1ca;
background:#effaf3;
color:#176b42;
border-radius:10px;
font-size:13px;
font-weight:650';
form.parentElement.appendChild(notice);
}notice.textContent='Password berhasil diperbarui. Sesi perangkat lain telah diakhiri.';
notice.classList.remove('hidden');
toast('Password berhasil diperbarui.');
}catch(err){$('#passworderror').textContent=err.message;
}finally{btn.disabled=false;
btn.textContent='Simpan Kata Sandi';
}};
$('#deleteform').onsubmit=async e=>{e.preventDefault();
const f=new FormData(e.currentTarget),currentPassword=String(f.get('currentPassword')||''),confirmation=String(f.get('confirmation')||'');
if(confirmation!=='HAPUS AKUN'){$('#deleteerror').textContent='Ketik HAPUS AKUN dengan benar untuk melanjutkan.';
return;
}if(!confirm('Akun, seluruh cron jobs, dan riwayat eksekusi akan dihapus permanen. Tindakan ini tidak dapat dibatalkan. Lanjutkan?'))return;
const btn=e.currentTarget.querySelector('button[type=submit]');
btn.disabled=true;
btn.textContent='Menghapus…';
$('#deleteerror').textContent='';
try{await api('/account/delete',{method:'POST',body:{currentPassword,confirmation}});
me=null;
jobs=[];
page='jobs';
showAuth('login');
toast('Akun dan seluruh datanya berhasil dihapus.');
}catch(err){$('#deleteerror').textContent=err.message;
btn.disabled=false;
btn.textContent='Hapus Akun Permanen';
}};
}}
function jobHtml(j){const status=j.last_status||'never';
const statusText=status==='never'?'Belum pernah':status==='running'?'Berjalan':status==='success'?'Berhasil':'Gagal';
const badge=status==='success'?'ok':status==='failed'?'bad':'off';
return '<article class="job"><div><div style="display:flex;
gap:8px;
align-items:center;
flex-wrap:wrap"><span class="jobtitle">'+esc(j.title)+'</span><span class="pill '+(j.enabled?'on':'off')+'">'+(j.enabled?'Aktif':'Nonaktif')+'</span><span class="pill '+badge+'">'+statusText+(j.last_http_code?' · HTTP '+j.last_http_code:'')+'</span></div><div class="joburl">'+esc(j.url)+'</div><div class="jobmeta"><span>'+esc(scheduleText(j.schedule_json))+'</span><span>Berikutnya: '+fmt(j.enabled?j.next_run_at:null)+'</span><span>Terakhir: '+fmt(j.last_run_at)+'</span></div></div><div class="actions"><button class="btn secondary small" data-action="run" data-id="'+esc(j.id)+'">Jalankan</button><button class="btn secondary small" data-action="toggle" data-id="'+esc(j.id)+'">'+(j.enabled?'Jeda':'Aktifkan')+'</button><button class="btn secondary small" data-action="edit" data-id="'+esc(j.id)+'">Edit</button><button class="btn danger small" data-action="delete" data-id="'+esc(j.id)+'">Hapus</button></div></article>';
}
async function reloadJobs(){const d=await api('/jobs');
jobs=d.jobs||[];
render();
}
async function jobAction(action,id){const j=jobs.find(x=>x.id===id);
if(!j)return;
if(action==='delete'){if(!confirm('Hapus cron job "'+j.title+'" beserta riwayatnya?'))return;
try{await api('/jobs/'+id,{method:'DELETE'});
toast('Cron job dihapus');
await reloadJobs();
}catch(e){toast(e.message);
}return;
}if(action==='edit'){openJob(j);
return;
}if(action==='toggle'){try{await api('/jobs/'+id,{method:'PATCH',body:{enabled:!j.enabled}});
toast(j.enabled?'Cron job dijeda':'Cron job diaktifkan');
await reloadJobs();
}catch(e){toast(e.message);
}return;
}if(action==='run'){const b=document.querySelector('[data-action="run"][data-id="'+CSS.escape(id)+'"]');
if(b){b.disabled=true;
b.textContent='Menjalankan…';
}try{const d=await api('/jobs/'+id+'/run',{method:'POST',body:{}});
toast('Eksekusi selesai: '+d.status+(d.http_code?' · HTTP '+d.http_code:''));
await reloadJobs();
}catch(e){toast(e.message);
if(b){b.disabled=false;
b.textContent='Jalankan';
}}}}
function openJob(j){editing=j||null;
let s={type:'interval',minutes:15,timezone:'Asia/Singapore',time:'09:00',weekday:1,day:1,month:1,cron:'*/15 * * * *'};
if(j){try{s=JSON.parse(j.schedule_json);
}catch(e){}}const timezones=['Asia/Singapore','Asia/Kuala_Lumpur','Asia/Jakarta','Asia/Makassar','Asia/Jayapura','UTC','Asia/Tokyo','Europe/London','America/New_York'];
const html='<div class="modal" id="jobmodal"><section class="modalcard"><div class="modalhead"><h2>'+(j?'Edit cron job':'Buat cron job')+'</h2><button class="close" id="closemodal">×</button></div><form id="jobform"><div class="field"><label>Nama job</label><input name="title" maxlength="80" required value="'+esc(j?j.title:'')+'" placeholder="Contoh: Ping website utama"></div><div class="field"><label>URL yang akan dipanggil</label><input name="url" type="url" required value="'+esc(j?j.url:'')+'" placeholder="https://contoh.com/cron.php"><div class="hint">Gunakan URL publik dengan protokol http:// atau https://. Metode yang digunakan adalah GET.</div></div><div class="field"><label>Jadwal eksekusi</label><select name="type" id="schedtype"><option value="interval" '+(s.type==='interval'?'selected':'')+'>Setiap interval</option><option value="daily" '+(s.type==='daily'?'selected':'')+'>Setiap hari</option><option value="weekly" '+(s.type==='weekly'?'selected':'')+'>Setiap minggu</option><option value="monthly" '+(s.type==='monthly'?'selected':'')+'>Setiap bulan</option><option value="yearly" '+(s.type==='yearly'?'selected':'')+'>Setiap tahun</option><option value="custom" '+(s.type==='custom'?'selected':'')+'>Custom cron expression</option></select></div><div id="schedulefields"></div><label class="checkrow"><input type="checkbox" name="save_history" '+(!j||j.save_history?'checked':'')+'> Simpan respons/riwayat eksekusi</label><label class="checkrow"><input type="checkbox" name="enabled" '+(!j||j.enabled?'checked':'')+'> Aktifkan job setelah disimpan</label><div id="joberror" class="error"></div><div class="formfooter"><button type="button" class="btn secondary" id="canceljob">Batal</button><button type="submit" class="btn">Simpan job</button></div></form></section></div>';

const old=$('#jobmodal');
if(old)old.remove();
app.insertAdjacentHTML('beforeend',html);

function fields(){const t=$('#schedtype').value;
const z='<div class="field"><label>Zona waktu</label><select name="timezone">'+timezones.map(v=>'<option '+((s.timezone||'Asia/Singapore')===v?'selected':'')+'>'+v+'</option>').join('')+'</select><div class="hint">Zona waktu dipakai untuk jadwal harian, mingguan, bulanan, dan tahunan.</div></div>';
let f='';
if(t==='interval'){const opts=[1,2,5,10,15,30,60,120,180,240,360,480,720];
f='<div class="field"><label>Jalankan setiap</label><select name="minutes">'+opts.map(v=>'<option value="'+v+'" '+(Number(s.minutes)===v?'selected':'')+'>'+(v<60?v+' menit':(v/60)+' jam')+'</option>').join('')+'</select></div>';
}if(t==='daily')f='<div class="grid2"><div class="field"><label>Jam</label><input type="time" name="time" value="'+esc(s.time||'09:00')+'" required></div></div>'+z;
if(t==='weekly')f='<div class="grid2"><div class="field"><label>Hari</label><select name="weekday">'+['Minggu','Senin','Selasa','Rabu','Kamis','Jumat','Sabtu'].map((v,i)=>'<option value="'+i+'" '+(Number(s.weekday)===i?'selected':'')+'>'+v+'</option>').join('')+'</select></div><div class="field"><label>Jam</label><input type="time" name="time" value="'+esc(s.time||'09:00')+'" required></div></div>'+z;
if(t==='monthly')f='<div class="grid2"><div class="field"><label>Tanggal (1–28)</label><input type="number" min="1" max="28" name="day" value="'+esc(s.day||1)+'" required></div><div class="field"><label>Jam</label><input type="time" name="time" value="'+esc(s.time||'09:00')+'" required></div></div>'+z;
if(t==='yearly')f='<div class="grid2"><div class="field"><label>Bulan</label><select name="month">'+['Januari','Februari','Maret','April','Mei','Juni','Juli','Agustus','September','Oktober','November','Desember'].map((v,i)=>'<option value="'+(i+1)+'" '+(Number(s.month)===i+1?'selected':'')+'>'+v+'</option>').join('')+'</select></div><div class="field"><label>Tanggal (1–28)</label><input type="number" min="1" max="28" name="day" value="'+esc(s.day||1)+'" required></div><div class="field"><label>Jam</label><input type="time" name="time" value="'+esc(s.time||'09:00')+'" required></div></div>'+z;
if(t==='custom')f='<div class="field"><label>Ekspresi cron (UTC)</label><input name="cron" value="'+esc(s.cron||'*/15 * * * *')+'" placeholder="*/15 * * * *" required><div class="hint">Format 5 kolom: menit jam tanggal bulan hari. Contoh: */5 * * * * (setiap 5 menit).</div></div>';
$('#schedulefields').innerHTML=f;
}
$('#schedtype').onchange=()=>{s.type=$('#schedtype').value;
fields();
};
fields();
$('#closemodal').onclick=$('#canceljob').onclick=()=>$('#jobmodal').remove();
$('#jobmodal').onclick=e=>{if(e.target.id==='jobmodal')$('#jobmodal').remove();
};

$('#jobform').onsubmit=async e=>{e.preventDefault();
const f=new FormData(e.currentTarget),type=f.get('type');
const schedule={type};
if(type==='interval')schedule.minutes=Number(f.get('minutes'));
if(['daily','weekly','monthly','yearly'].includes(type)){schedule.time=f.get('time');
schedule.timezone=f.get('timezone');
}if(type==='weekly')schedule.weekday=Number(f.get('weekday'));
if(type==='monthly')schedule.day=Number(f.get('day'));
if(type==='yearly'){schedule.day=Number(f.get('day'));
schedule.month=Number(f.get('month'));
}if(type==='custom')schedule.cron=f.get('cron');
const body={title:f.get('title'),url:f.get('url'),schedule,save_history:f.has('save_history'),enabled:f.has('enabled')};
const btn=e.currentTarget.querySelector('button[type=submit]');
btn.disabled=true;
btn.textContent='Menyimpan…';
try{await api(j?'/jobs/'+j.id:'/jobs',{method:j?'PATCH':'POST',body});
$('#jobmodal').remove();
toast(j?'Cron job diperbarui':'Cron job dibuat');
await reloadJobs();
}catch(err){$('#joberror').textContent=err.message;
btn.disabled=false;
btn.textContent='Simpan job';
}};

}
function showDetails(log){if(!log)return;
let headers={};
try{headers=JSON.parse(log.response_headers||'{}')}catch(e){}const rows=Object.entries(headers).sort((a,b)=>a[0].localeCompare(b[0]));
const headerText=rows.map(([k,v])=>k+': '+v).join(String.fromCharCode(10));
const info=rows.length?headerText:'Header respons belum tersedia untuk eksekusi ini. Eksekusi lama dibuat sebelum fitur Details ditambahkan.';
const modal='<div class="modal" id="detailsmodal"><section class="modalcard"><div class="modalhead"><h2>Execution details</h2><button class="close" id="closedetails" type="button">×</button></div><div class="detailmeta"><div><b>Waktu eksekusi</b><br>'+esc(fmt(log.executed_at))+'</div><div><b>Status</b><br>'+esc(log.status==='success'?'Berhasil':'Gagal')+' · HTTP '+esc(log.http_code||'—')+'</div><div><b>Durasi</b><br>'+esc(log.duration_ms)+' ms</div></div><h3 style="font-size:14px;
margin:16px 0 8px">Response headers</h3><pre class="detailspre">'+esc(info)+'</pre><div class="formfooter"><button class="btn secondary" id="closeDetailsBottom" type="button">Tutup</button></div></section></div>';
document.body.insertAdjacentHTML('beforeend',modal);
const close=()=>document.getElementById('detailsmodal')?.remove();
document.getElementById('closedetails').onclick=close;
document.getElementById('closeDetailsBottom').onclick=close;
document.getElementById('detailsmodal').onclick=e=>{if(e.target.id==='detailsmodal')close();
};
}async function loadHistory(){const box=$('#historybox');
if(!box)return;
try{const d=await api('/history');
if(!d.logs.length){box.innerHTML='<div class="empty"><strong>Belum ada riwayat</strong>Aktifkan opsi simpan riwayat pada job untuk mencatat eksekusinya.</div>';
return;
}box.innerHTML='<div class="tablewrap"><table class="historytable"><thead><tr><th>Job</th><th>Waktu</th><th>Status</th><th>HTTP</th><th>Durasi</th><th>Pesan</th><th>Details</th></tr></thead><tbody>'+d.logs.map(x=>'<tr><td><strong>'+esc(x.title)+'</strong></td><td>'+fmt(x.executed_at)+'</td><td><span class="pill '+(x.status==='success'?'ok':'bad')+'">'+(x.status==='success'?'Berhasil':'Gagal')+'</span></td><td>'+esc(x.http_code||'—')+'</td><td>'+esc(x.duration_ms)+' ms</td><td>'+esc(x.message)+'</td><td><button type=button class=detailbtn data-details='+esc(x.id)+'>DETAILS</button></td></tr>').join('')+'</tbody></table></div>';
box.querySelectorAll('[data-details]').forEach(b=>{b.onclick=()=>showDetails(d.logs.find(x=>x.id===b.dataset.details));
});
}catch(e){box.textContent=e.message;
}}
async function boot(){const resetToken=new URLSearchParams(location.search).get('reset');
if(resetToken){me=null;
showAuth('reset',resetToken);
return;
}try{const d=await api('/me');
me=d.user;
jobs=d.jobs||[];
render();
}catch(e){me=null;
showAuth('login');
}}
boot();

})();

