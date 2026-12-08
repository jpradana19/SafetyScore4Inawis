# Glosarium risiko cuaca kapal pada INA-WIS / INA-WIS Vessel Weather Risk Glossary

Menjelaskan metode di balik Skor Keselamatan (Safety Score) dan lapisan Risiko Cuaca (Weather Risk) per tipe kapal pada INA-WIS.

Explains the method behind the Safety Score and the Weather Risk layer for each vessel type in INA-WIS.

Setiap bagian ditulis dua kali: Bahasa Indonesia dahulu, lalu English.
Each section is written twice: Bahasa Indonesia first, then English.

---

## A. Pengantar singkat / Quick Introduction

### Bahasa Indonesia

Dua produk ini menjawab pertanyaan yang sama: seberapa berbahaya cuaca laut bagi tipe kapal tertentu.

#### Skor Keselamatan

Angka 0 sampai 100 yang menunjukkan seberapa aman kondisi laut untuk satu tipe kapal. Makin tinggi, makin aman.

- Kegunaan: melihat kondisi di titik kapal pada jam tertentu.
- Catatan: dihitung per jam dan terpisah untuk setiap tipe kapal.

#### Risiko Cuaca

Peta berwarna Rendah, Sedang, atau Tinggi untuk tiap tipe kapal. Peta ini disusun dari hitungan yang sama dengan Skor Keselamatan, lalu diringkas menjadi tiga tingkat agar mudah dibaca di peta.

- Kegunaan: melihat daerah yang perlu diwaspadai pada hari prakiraan yang dipilih.
- Catatan: satu peta mewakili satu hari, bukan satu jam.

#### Empat tipe kapal

Nelayan, Tongkang, Ferry, dan Kapal Besar. Setiap tipe punya kepekaan berbeda terhadap angin, gelombang, dan arus, sehingga kondisi laut yang sama bisa menghasilkan tingkat risiko berbeda.

- Contoh: gelombang yang masih wajar bagi kapal besar dapat sudah berbahaya bagi perahu nelayan.

### English

These two products answer the same question: how dangerous sea weather is for a given vessel type.

#### Safety Score

A number from 0 to 100 showing how safe sea conditions are for one vessel type. Higher means safer.

- Use: check conditions at a vessel's position for a specific hour.
- Note: calculated hourly and separately for each vessel type.

#### Weather Risk

A map colored Low, Moderate, or High for each vessel type. It is built from the same calculation as the Safety Score, then summarized into three levels so it is easy to read on the map.

- Use: spot areas that need attention on the selected forecast day.
- Note: one map represents one day, not one hour.

#### Four vessel types

Fishing boat, Barge, Ferry, and Large vessel. Each type reacts differently to wind, waves, and currents, so the same sea conditions can give different risk levels.

- Example: waves that are still manageable for a large ship can already be dangerous for a fishing boat.

---

## B. Istilah risiko per tipe kapal / Shipping Risk Terms by Vessel Type

### Bahasa Indonesia

#### Nelayan

Tingkat bahaya cuaca laut untuk perahu nelayan, yang umumnya kecil dan mudah terombang-ambing gelombang dan angin. Makin tinggi risikonya, makin berbahaya untuk melaut.

- Contoh: tipe ini paling cepat naik ke risiko Sedang atau Tinggi saat gelombang naik.
- Kegunaan: membantu nelayan menimbang berangkat atau menunda.

#### Tongkang

Tingkat bahaya cuaca laut untuk tongkang: kapal datar tanpa mesin yang biasanya ditarik kapal tunda. Tongkang rentan terhadap gelombang dan arus, sehingga risiko tinggi menandakan kondisi tarik yang berbahaya.

- Catatan: kelompok ini juga mencakup kapal penarik dan kapal servis.

#### Ferry

Tingkat bahaya cuaca laut untuk kapal penyeberangan penumpang dan kendaraan. Risiko tinggi berarti angin dan gelombang dapat membahayakan penumpang, sehingga pelayaran dapat ditunda.

- Catatan: kelompok ini juga mencakup kapal penumpang dan kapal pesiar.

#### Kapal Besar

Tingkat bahaya cuaca laut untuk kapal besar (kargo, kontainer, tanker, dan kapal niaga besar). Menunjukkan kondisi yang dapat memengaruhi stabilitas, muatan, dan keselamatan navigasi.

- Catatan: kapal besar lebih tahan terhadap gelombang, sehingga peringatan baru muncul pada kondisi laut yang lebih berat.

#### Penilaian risiko keseluruhan

Gambaran bahaya cuaca laut (gelombang, angin, arus) untuk keselamatan pelayaran, dibaca menurut tipe kapal yang dipilih.

- Catatan: peta tidak menggabungkan keempat tipe menjadi satu angka. Pilih tipe yang sesuai dengan kapal Anda.

### English

#### Fishing boat

Marine weather hazard level for fishing boats, which are usually small and easily tossed by waves and wind. The higher the risk, the more dangerous it is to go to sea.

- Example: this type reaches Moderate or High risk the fastest as waves rise.
- Use: helps fishers decide whether to sail or wait.

#### Barge

Marine weather hazard level for barges: flat, unpowered vessels usually towed by tugboats. Barges are vulnerable to waves and currents, so high risk signals dangerous towing conditions.

- Note: this group also covers tugs and service vessels.

#### Ferry

Marine weather hazard level for ferries (passenger and vehicle crossings). High risk means wind and waves may endanger passenger safety, so crossings may be postponed.

- Note: this group also covers passenger ships and cruise ships.

#### Large vessel

Marine weather hazard level for large vessels (cargo, container, tanker, and large merchant ships). Indicates conditions that may affect stability, loading, and safe navigation.

- Note: large ships tolerate waves better, so a warning appears only in heavier sea conditions.

#### Overall risk assessment

An overview of marine weather hazards (waves, wind, currents) for shipping safety, read for the vessel type you select.

- Note: the map does not merge the four types into one number. Choose the type that matches your vessel.

---

## C. Tingkat risiko dan warna / Risk Levels

### Bahasa Indonesia

Peta Risiko Cuaca memakai tiga tingkat dan satu keterangan tanpa data.

#### Rendah

Kondisi laut relatif aman untuk tipe kapal yang dipilih.

- Kegunaan: pelayaran umumnya dapat berjalan seperti biasa dengan tetap memantau perubahan cuaca.
- Catatan teknis: risiko model di bawah 0,30 (Skor Keselamatan di atas 70).

#### Sedang

Kondisi mulai mendekati batas aman. Perlu berhati-hati dan memantau prakiraan.

- Kegunaan: zona waspada sebelum mencapai batas operasional.
- Catatan teknis: risiko model 0,30 sampai di bawah 0,60 (Skor Keselamatan 40 sampai 70).

#### Tinggi

Kondisi mendekati atau melewati batas aman. Pelayaran sebaiknya ditunda atau dihindari, terutama untuk kapal kecil.

- Catatan teknis: risiko model 0,60 ke atas (Skor Keselamatan 40 ke bawah).

#### Tanpa data

Area tanpa nilai yang dapat dihitung, misalnya daratan atau data model tidak tersedia.

- Catatan: area tanpa data bukan berarti aman.

### English

The Weather Risk map uses three levels and one no-data label.

#### Low

Sea conditions are relatively safe for the selected vessel type.

- Use: sailing can generally proceed as usual while keeping an eye on weather changes.
- Technical note: model risk below 0.30 (Safety Score above 70).

#### Moderate

Conditions are approaching the safe limit. Take care and follow the forecast.

- Use: a caution zone before the operating limit is reached.
- Technical note: model risk from 0.30 up to below 0.60 (Safety Score 40 to 70).

#### High

Conditions are near or beyond the safe limit. Sailing should be postponed or avoided, especially for small vessels.

- Technical note: model risk of 0.60 or more (Safety Score 40 or below).

#### No data

An area with no value that can be calculated, such as land or missing model data.

- Note: no data does not mean safe.

---

## D. Skor Keselamatan / Safety Score

### Bahasa Indonesia

#### Skor Keselamatan

Angka 0 sampai 100. Skor tinggi berarti kondisi laut lebih aman, skor rendah berarti lebih berbahaya. Skor dihitung terpisah untuk Nelayan, Tongkang, Ferry, dan Kapal Besar.

- Contoh: skor 85 untuk Ferry berarti kondisi aman. Skor 30 berarti mendekati bahaya.
- Kegunaan: membaca kondisi di posisi kapal pada jam tertentu.
- Catatan: skor memakai kelas kapal yang dikenali dari data AIS dan sumber pendukung. Jika kelas kapal tidak diketahui, skor tidak dapat diambil.

#### Model logit

Cara menghitung risiko cuaca laut untuk satu tipe kapal. Angin, tinggi gelombang, dan arus digabung dengan bobot yang berbeda untuk tiap tipe. Hasilnya adalah risiko model antara 0 dan 1. Dari nilai itu dibentuk Skor Keselamatan dan tingkat Risiko Cuaca.

- Contoh: gelombang diberi bobot lebih besar untuk Nelayan daripada untuk Kapal Besar, sehingga gelombang yang sama lebih cepat menaikkan risiko Nelayan.
- Kegunaan: satu hitungan yang sama dipakai untuk skor jam-an dan peta risiko harian.
- Catatan: tiap tipe kapal punya bobot sendiri. Panjang kapal, muatan, dan kondisi mesin tidak masuk hitungan.
- Dasar ilmiah: Heij dan Knapp (2015), [pengaruh angin dan gelombang terhadap risiko kecelakaan kapal per tipe](https://doi.org/10.1016/j.trd.2015.04.016).

#### Risiko model

Nilai antara 0 dan 1 dari model logit yang menunjukkan kemungkinan kondisi laut berbahaya bagi satu tipe kapal. Skor Keselamatan adalah kebalikannya: makin besar risiko, makin kecil skor.

- Contoh: risiko 0,25 setara Skor Keselamatan 75.
- Catatan: Risiko Cuaca membaca nilai yang sama ini, lalu mengelompokkannya menjadi Rendah, Sedang, atau Tinggi.

### English

#### Safety Score

A number from 0 to 100. A high score means safer sea conditions, a low score means more dangerous. It is calculated separately for Fishing boat, Barge, Ferry, and Large vessel.

- Example: a score of 85 for a Ferry means safe conditions. A score of 30 means close to dangerous.
- Use: read conditions at a vessel's position for a specific hour.
- Note: the score uses the vessel class recognized from AIS data and supporting sources. If the class is unknown, no score can be retrieved.

#### Logit model

The way marine weather risk is calculated for one vessel type. Wind, wave height, and current are combined with different weights for each type. The result is a model risk between 0 and 1. From that value come the Safety Score and the Weather Risk levels.

- Example: waves are weighted more for Fishing boats than for Large vessels, so the same waves raise Fishing boat risk faster.
- Use: the same calculation feeds both the hourly score and the daily risk map.
- Note: each vessel type has its own weights. Vessel length, cargo, and engine condition are not included.
- Scientific basis: Heij and Knapp (2015), [effects of wind and waves on ship incident risk by vessel type](https://doi.org/10.1016/j.trd.2015.04.016).

#### Model risk

A value between 0 and 1 from the logit model showing how likely sea conditions are to be dangerous for one vessel type. The Safety Score is its opposite: the larger the risk, the smaller the score.

- Example: a risk of 0.25 equals a Safety Score of 75.
- Note: Weather Risk reads this same value, then groups it into Low, Moderate, or High.

---

## E. Parameter pembentuk / Input Parameters

### Bahasa Indonesia

Tiga parameter laut dipakai untuk menghitung kedua produk.

#### Angin

Kecepatan angin dalam knot pada permukaan laut. Angin kuat membangun gelombang tinggi dan memengaruhi arah serta kecepatan kapal.

- Kegunaan: salah satu dari tiga bahan utama hitungan.
- Sumber data: angin permukaan dari model atmosfer (komponen u10 dan v10), disesuaikan ke grid gelombang dan ke interval satu jam.

#### Tinggi gelombang signifikan

Rata-rata tinggi sepertiga gelombang tertinggi di suatu area, dalam meter. Makin besar, makin berbahaya bagi kapal.

- Contoh: 2,5 m berarti sebagian besar gelombang tertinggi di titik itu sekitar 2,5 m.
- Kegunaan: bahan hitungan dengan pengaruh terbesar pada Nelayan dan Tongkang.
- Sumber data: model gelombang.

#### Kecepatan arus

Kecepatan gerak air permukaan laut dalam cm/s, tanpa memperhatikan arahnya. Arus kuat dapat menggeser posisi kapal dan memperlambat pelayaran.

- Catatan: arus memberi pengaruh lebih kecil dibanding angin dan gelombang, tetapi tetap ikut dihitung.
- Sumber data: model arus laut pada permukaan.

### English

Three sea parameters are used to calculate both products.

#### Wind

Wind speed in knots at the sea surface. Strong wind builds high waves and affects a vessel's course and speed.

- Use: one of the three main ingredients of the calculation.
- Data source: surface wind from the atmosphere model (u10 and v10 components), matched to the wave grid and to one-hour steps.

#### Significant wave height

The average height of the highest one-third of waves in an area, in meters. Larger values are more dangerous for vessels.

- Example: 2.5 m means most of the highest waves at that point are around 2.5 m.
- Use: the ingredient with the largest influence for Fishing boats and Barges.
- Data source: wave model.

#### Current speed

Surface sea water movement speed in cm/s, regardless of direction. Strong currents can shift a vessel's position and slow a voyage.

- Note: currents have a smaller influence than wind and waves, but are still included.
- Data source: ocean current model at the surface.

---

## F. Cara waktu dihitung / How Time Is Handled

### Bahasa Indonesia

#### Per jam (Skor Keselamatan)

Skor dihitung untuk setiap jam prakiraan. Cocok untuk melihat kapan kondisi memburuk atau membaik.

#### Per hari (Risiko Cuaca)

Satu peta mewakili satu hari kalender UTC, dari pukul 00.00 sampai sebelum 24.00 UTC. Pada setiap titik, tingkat yang ditampilkan adalah yang terburuk di antara jam-jam pada hari itu.

- Contoh: jika hanya satu jam pada hari itu berada pada tingkat Tinggi, titik tersebut tetap berwarna Tinggi.
- Alasan dipakai: peta harian yang aman untuk perencanaan, karena tidak melewatkan jam yang berbahaya.
- Catatan: hari terakhir prakiraan bisa lebih pendek dari 24 jam, tetapi tetap dihitung dari jam yang tersedia.

#### UTC dan WIB

UTC adalah waktu acuan dunia. WIB = UTC + 7 jam, sehingga satu hari UTC berjalan dari pukul 07.00 WIB sampai 07.00 WIB berikutnya.

- Catatan: peta tertanggal 00.00 UTC mencakup pagi sampai pagi berikutnya menurut WIB.

### English

#### Hourly (Safety Score)

The score is calculated for every forecast hour. Good for seeing when conditions worsen or improve.

#### Daily (Weather Risk)

One map represents one UTC calendar day, from 00:00 up to before 24:00 UTC. At each point, the level shown is the worst among the hours of that day.

- Example: if only one hour of that day is at High level, the point is still colored High.
- Why it is used: a daily map that is safe for planning, because it does not miss a dangerous hour.
- Note: the last forecast day can be shorter than 24 hours, but is still calculated from the hours available.

#### UTC and WIB

UTC is the world reference time. WIB (Western Indonesia Time) = UTC + 7 hours, so one UTC day runs from 07:00 WIB to 07:00 WIB the next day.

- Note: a map dated 00:00 UTC covers morning to the next morning in WIB.

---

## G. Dari mana datanya / Data Source

### Bahasa Indonesia

#### Prakiraan laut OFS

Prakiraan kondisi laut dan atmosfer dari Ocean Forecast System (OFS) yang diperbarui setiap siklus prakiraan. Tiga kelompok data dipakai: gelombang, arus laut, dan angin permukaan.

- Sumber data: model gelombang INACAWO atau INAWAVES (tinggi gelombang), model arus laut, dan model atmosfer (angin permukaan).
- Resolusi: mengikuti grid model gelombang. Data angin yang lebih kasar disesuaikan ke grid itu.
- Pemakaian: prakiraan mencapai sekitar sepuluh hari ke depan. Kepastian menurun untuk hari yang lebih jauh.

#### Siklus prakiraan

Satu putaran hitung OFS. Produk di peta selalu diambil dari siklus lengkap terbaru.

- Catatan: bila siklus terbaru belum selesai, peta memakai siklus lengkap sebelumnya.

#### Kelas kapal

Kelas kapal ditentukan dari kode jenis kapal pada AIS, lalu dilengkapi sumber lain bila perlu.

- Contoh: kapal ikan menjadi Nelayan, kapal penumpang menjadi Ferry, kapal kargo dan tanker menjadi Kapal Besar, tongkang dan kapal tunda menjadi Tongkang.

### English

#### OFS sea forecast

Sea and atmosphere forecasts from the Ocean Forecast System (OFS), updated each forecast cycle. Three data groups are used: waves, ocean currents, and surface wind.

- Data source: INACAWO or INAWAVES wave model (wave height), ocean current model, and atmosphere model (surface wind).
- Resolution: follows the wave model grid. Coarser wind data is matched to that grid.
- Use: the forecast reaches about ten days ahead. Certainty decreases for later days.

#### Forecast cycle

One OFS calculation run. Products on the map always come from the latest complete cycle.

- Note: if the newest cycle is not finished yet, the map uses the previous complete cycle.

#### Vessel class

The vessel class is determined from the AIS ship type code, then completed with other sources when needed.

- Example: fishing vessels become Fishing boat, passenger vessels become Ferry, cargo ships and tankers become Large vessel, barges and tugs become Barge.

---

## H. Dasar penentuan tingkat risiko / Basis for the Risk Levels

### Bahasa Indonesia

#### Batas aman BMKG

Batas operasional yang disampaikan Meteorologi Maritim BMKG dalam imbauan keselamatan pelayaran. Batas ini menjadi jangkar penentuan tingkat Tinggi.

| Tipe kapal | Angin | Tinggi gelombang |
|------------|------:|-----------------:|
| Nelayan | di atas 15 knot | di atas 1,25 m |
| Tongkang | di atas 16 knot | di atas 1,50 m |
| Ferry | di atas 21 knot | di atas 2,50 m |
| Kapal Besar | di atas 27 knot | di atas 4,00 m |

- Catatan: angka berasal dari imbauan pejabat BMKG yang dikutip media resmi, belum dari satu dokumen regulasi baku. Untuk operasional, nilai ini sebaiknya dicocokkan dengan teks baku BMKG Maritim.

#### Pemotongan tingkat (EALD)

Cara mengubah risiko model menjadi tiga tingkat dengan batas yang dikaitkan ke batas aman BMKG, bukan ke pembagian statistik. Satu pasang batas (0,30 dan 0,60) dipakai untuk semua tipe kapal. Perbedaan antar tipe sudah tercermin di cara risiko model dihitung.

- Kegunaan: warna yang sama berarti tingkat bahaya model yang sama, apa pun tipe kapalnya.
- Dasar ilmiah: Heij dan Knapp (2015), [pengaruh angin dan gelombang terhadap risiko kecelakaan kapal per tipe](https://doi.org/10.1016/j.trd.2015.04.016); Wynants dkk. (2019), [batas risiko harus mengikuti konteks keputusan](https://doi.org/10.1186/s12916-019-1423-5); WMO (2015), [panduan prakiraan berbasis dampak](https://etrp.wmo.int/pluginfile.php/16270/mod_resource/content/0/wmo_1150_en.pdf).

### English

#### BMKG safe limits

Operating limits announced by BMKG Maritime Meteorology in shipping safety advisories. These limits anchor the High level.

| Vessel type | Wind | Wave height |
|-------------|-----:|------------:|
| Fishing boat | above 15 knots | above 1.25 m |
| Barge | above 16 knots | above 1.50 m |
| Ferry | above 21 knots | above 2.50 m |
| Large vessel | above 27 knots | above 4.00 m |

- Note: the figures come from BMKG officials' advisories quoted by official media, not from a single standard regulation document. For operations, these values should be checked against BMKG Maritime's official text.

#### Level cutting (EALD)

The way model risk is turned into three levels, with limits tied to BMKG safe limits rather than statistical splits. One pair of limits (0.30 and 0.60) is used for all vessel types. Differences between types are already reflected in how model risk is calculated.

- Use: the same color means the same model hazard level, whatever the vessel type.
- Scientific basis: Heij and Knapp (2015), [effects of wind and waves on ship incident risk by vessel type](https://doi.org/10.1016/j.trd.2015.04.016); Wynants et al. (2019), [risk thresholds should follow the decision context](https://doi.org/10.1186/s12916-019-1423-5); WMO (2015), [impact-based forecast guidelines](https://etrp.wmo.int/pluginfile.php/16270/mod_resource/content/0/wmo_1150_en.pdf).

---

## I. Batasan / Limitations

### Bahasa Indonesia

Peta dan skor ini membantu perencanaan. Keduanya memberi gambaran kondisi laut, bukan keputusan akhir.

- Hanya angin, tinggi gelombang, dan arus yang diperhitungkan. Panjang kapal, muatan, kondisi mesin, dan pengalaman awak tidak ikut dihitung.
- Peta ini bukan izin berlayar dan bukan pengganti peringatan resmi BMKG.
- Risiko Cuaca menampilkan kondisi terburuk dalam satu hari, sehingga peta bisa tampak lebih berat daripada kondisi pada jam tertentu. Gunakan Skor Keselamatan untuk melihat per jam.
- Kepastian prakiraan menurun untuk hari yang lebih jauh.
- Kondisi lokal di dekat pantai, pelabuhan, atau selat sempit dapat berbeda dari grid model.
- Koefisien hitungan berasal dari model tetap dan belum dikalibrasi ulang dengan data kejadian di wilayah tertentu.

Rincian metode ada di dokumen teknis: spesifikasi [Vessel Weather Risk](../rnd/vessel_weather_risk_service_plan.md), [riset tingkat risiko](../rnd/vessel_weather_risk_layer_research.md), dan README [vessel_safety_score](../vessel_safety_score/README.md), [vessel_weather_risk](../vessel_weather_risk/README.md), serta [vessel_class_service](../vessel_class_service/README.md).

Glosarium ini untuk informasi umum. Untuk definisi teknis resmi dan informasi terbaru, silakan merujuk ke sumber resmi BMKG.

### English

These maps and scores help with planning. They give an overview of sea conditions, not a final decision.

- Only wind, wave height, and current are considered. Vessel length, cargo, engine condition, and crew experience are not.
- This map is not a permit to sail and does not replace official BMKG warnings.
- Weather Risk shows the worst condition within a day, so the map may look heavier than conditions at a specific hour. Use the Safety Score for the hourly view.
- Forecast certainty decreases for later days.
- Local conditions near coasts, ports, or narrow straits can differ from the model grid.
- The calculation coefficients come from a fixed model and have not been recalibrated with incident data for specific regions.

Method details are in the technical documents: the [Vessel Weather Risk](../rnd/vessel_weather_risk_service_plan.md) specification, the [risk level research](../rnd/vessel_weather_risk_layer_research.md), and the READMEs of [vessel_safety_score](../vessel_safety_score/README.md), [vessel_weather_risk](../vessel_weather_risk/README.md), and [vessel_class_service](../vessel_class_service/README.md).

This glossary is provided for public information only. For official technical definitions and the latest information, please refer to official BMKG sources.
