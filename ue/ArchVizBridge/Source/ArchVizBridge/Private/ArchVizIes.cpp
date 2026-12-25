// SPDX-License-Identifier: MIT

#include "ArchVizIes.h"

#include "Engine/TextureLightProfile.h"
#include "TextureResource.h"
#include <cstdlib>

namespace ArchViz
{
	namespace
	{
		constexpr int32 MaxBytes = 2 * 1024 * 1024;
		constexpr int32 MaxAngles = 721;
		/** Texels each way: 0.7 degrees of vertical angle. */
		constexpr int32 Side = 256;

		/** The numbers after the TILT line; space or comma between them. */
		struct FTokens
		{
			const ANSICHAR* At;

			static bool Between(ANSICHAR C) { return C == ' ' || C == ',' || C == '\t' || C == '\r' || C == '\n'; }

			/** False at the end. */
			bool Next(FAnsiStringView& Out)
			{
				while (*At && Between(*At))
				{
					++At;
				}
				const ANSICHAR* Start = At;
				while (*At && !Between(*At))
				{
					++At;
				}
				Out = FAnsiStringView(Start, static_cast<int32>(At - Start));
				return !Out.IsEmpty();
			}

			bool Number(double& Out)
			{
				FAnsiStringView Token;
				if (!Next(Token))
				{
					return false;
				}
				ANSICHAR* End = nullptr;
				Out = std::strtod(Token.GetData(), &End);
				return End == Token.GetData() + Token.Len() && FMath::IsFinite(Out);
			}

			bool Angles(int32 Count, TArray<double>& Out)
			{
				for (int32 I = 0; I < Count; ++I)
				{
					double Value = 0;
					if (!Number(Value) || (I > 0 && Value <= Out.Last()))
					{
						return false;
					}
					Out.Add(Value);
				}
				return true;
			}
		};

		bool Count(double Value, int32 Least, int32& Out)
		{
			Out = static_cast<int32>(Value);
			return Value >= Least && Value <= MaxAngles && Value == FMath::FloorToDouble(Value);
		}

		/** The angle's place in `Angles`: the index below it and the part of the way to the next. */
		void Place(const TArray<double>& Angles, double Value, int32& Below, int32& Above, double& Part)
		{
			Below = 0;
			while (Below + 1 < Angles.Num() && Angles[Below + 1] <= Value)
			{
				++Below;
			}
			Above = FMath::Min(Below + 1, Angles.Num() - 1);
			const double Step = Angles[Above] - Angles[Below];
			Part = Step > 0 ? FMath::Clamp((Value - Angles[Below]) / Step, 0.0, 1.0) : 0.0;
		}
	}

	double FIesTable::At(double VerticalDeg, double HorizontalDeg) const
	{
		if (VerticalDeg < Vertical[0] || VerticalDeg > Vertical.Last())
		{
			return 0;
		}
		double H = HorizontalDeg;
		const double Last = Horizontal.Last();
		if (Horizontal[0] == 90 && Last == 270)
		{
			// Mirrored in the 90 to 270 plane.
			H = H < 90 ? 180 - H : (H > 270 ? 540 - H : H);
		}
		else if (Last == 90)
		{
			H = FMath::Fmod(H, 180.0);
			H = H > 90 ? 180 - H : H;
		}
		else if (Last == 180)
		{
			H = H > 180 ? 360 - H : H;
		}
		int32 V0, V1, H0, H1;
		double VPart, HPart;
		Place(Vertical, VerticalDeg, V0, V1, VPart);
		Place(Horizontal, H, H0, H1, HPart);
		const auto Value = [&](int32 AtH, int32 AtV) { return Candela[AtH * Vertical.Num() + AtV]; };
		return FMath::Lerp(FMath::Lerp(Value(H0, V0), Value(H0, V1), VPart),
			FMath::Lerp(Value(H1, V0), Value(H1, V1), VPart), HPart);
	}

	bool ReadIes(TConstArrayView<uint8> Bytes, FIesTable& Out, FString& Error)
	{
		Out = FIesTable();
		const auto Fail = [&](const TCHAR* Why) {
			Error = Why;
			return false;
		};
		if (Bytes.Num() > MaxBytes)
		{
			return Fail(TEXT("the file is larger than 2 MiB"));
		}
		TArray<ANSICHAR> Text;
		Text.Append(reinterpret_cast<const ANSICHAR*>(Bytes.GetData()), Bytes.Num());
		Text.Add(0);
		const ANSICHAR* At = Text.GetData();
		bool bTilt = false;
		while (*At && !bTilt)
		{
			const ANSICHAR* End = At;
			while (*End && *End != '\n')
			{
				++End;
			}
			FAnsiStringView Line(At, static_cast<int32>(End - At));
			Line.TrimStartAndEndInline();
			At = *End ? End + 1 : End;
			if (Line.StartsWith("TILT="))
			{
				if (!Line.Equals("TILT=NONE", ESearchCase::CaseSensitive))
				{
					return Fail(TEXT("only TILT=NONE is read"));
				}
				bTilt = true;
			}
		}
		if (!bTilt)
		{
			return Fail(TEXT("there is no TILT= line"));
		}
		FTokens Tokens{ At };
		// Lamps, lumens per lamp, multiplier, the two counts, photometric
		// type, units, width, length, height, ballast, future use, watts.
		double Header[13];
		for (double& Value : Header)
		{
			if (!Tokens.Number(Value))
			{
				return Fail(TEXT("its header is incomplete"));
			}
		}
		int32 Vertical = 0, Horizontal = 0;
		if (!(Header[2] > 0) || !Count(Header[3], 2, Vertical) || !Count(Header[4], 1, Horizontal) || Header[5] != 1)
		{
			return Fail(TEXT("its multiplier, angle counts or photometric type cannot be used"));
		}
		if (!Tokens.Angles(Vertical, Out.Vertical) || !Tokens.Angles(Horizontal, Out.Horizontal))
		{
			return Fail(TEXT("its angles are missing or do not increase"));
		}
		const double V0 = Out.Vertical[0], V1 = Out.Vertical.Last();
		const double H0 = Out.Horizontal[0], H1 = Out.Horizontal.Last();
		const bool bVertical = (V0 == 0 || V0 == 90) && (V1 == 90 || V1 == 180);
		const bool bHorizontal = Horizontal == 1 || (H0 == 0 && (H1 == 90 || H1 == 180 || H1 == 360)) ||
			(H0 == 90 && H1 == 270);
		if (!bVertical || !bHorizontal)
		{
			return Fail(TEXT("its angles do not cover what their symmetry needs"));
		}
		Out.Candela.Reserve(Vertical * Horizontal);
		for (int32 I = 0; I < Vertical * Horizontal; ++I)
		{
			double Value = 0;
			if (!Tokens.Number(Value) || Value < 0)
			{
				return Fail(TEXT("a candela value is missing, below 0 or not a number"));
			}
			Value *= Header[2];
			Out.Peak = FMath::Max(Out.Peak, Value);
			Out.Candela.Add(Value);
		}
		if (!(Out.Peak > 0) || !FMath::IsFinite(Out.Peak))
		{
			return Fail(TEXT("every candela value is 0"));
		}
		FAnsiStringView Rest;
		if (Tokens.Next(Rest) && (!Rest.Equals("END", ESearchCase::CaseSensitive) || Tokens.Next(Rest)))
		{
			return Fail(TEXT("there is more after the candela values"));
		}
		return true;
	}

	UTextureLightProfile* MakeIesTexture(TConstArrayView<uint8> Bytes, FString& Why)
	{
		FIesTable Table;
		if (!ReadIes(Bytes, Table, Why))
		{
			return nullptr;
		}
		// Across, the vertical angle from 0 to 180; down, the horizontal one.
		TArray<FFloat16Color> Texels;
		Texels.SetNumUninitialized(Side * Side);
		double Sphere = 0;
		constexpr double VerticalStep = 180.0 / Side, HorizontalStep = 360.0 / Side;
		for (int32 Y = 0; Y < Side; ++Y)
		{
			for (int32 X = 0; X < Side; ++X)
			{
				const double Vertical = (X + 0.5) * VerticalStep;
				const double Share = Table.At(Vertical, (Y + 0.5) * HorizontalStep) / Table.Peak;
				Sphere += Share * FMath::Sin(FMath::DegreesToRadians(Vertical));
				Texels[Y * Side + X] = FFloat16Color(FLinearColor(Share, Share, Share, Share));
			}
		}
		Sphere *= FMath::DegreesToRadians(VerticalStep) * FMath::DegreesToRadians(HorizontalStep);
		if (!(Sphere > 0))
		{
			Why = TEXT("its beam is too narrow to show");
			return nullptr;
		}

		UTextureLightProfile* Texture = NewObject<UTextureLightProfile>(GetTransientPackage(), NAME_None, RF_Transient);
		FTexturePlatformData* Data = new FTexturePlatformData();
		Data->SizeX = Side;
		Data->SizeY = Side;
		Data->SetNumSlices(1);
		Data->PixelFormat = PF_FloatRGBA;
		FTexture2DMipMap* Mip = new FTexture2DMipMap(Side, Side, 1);
		Data->Mips.Add(Mip);
		Mip->BulkData.Lock(LOCK_READ_WRITE);
		const int64 Size = static_cast<int64>(Texels.Num()) * sizeof(FFloat16Color);
		FMemory::Memcpy(Mip->BulkData.Realloc(Size), Texels.GetData(), Size);
		Mip->BulkData.Unlock();
		Texture->SetPlatformData(Data);
		Texture->SRGB = false;
		Texture->CompressionSettings = TC_HDR;
		Texture->AddressX = TA_Clamp;
		Texture->AddressY = TA_Wrap;
		Texture->Brightness = static_cast<float>(Table.Peak);
		// A point light's lumens are its candela times 4 pi; the profile only
		// lets `Sphere` steradians' worth of the peak out.
		Texture->TextureMultiplier = static_cast<float>(4 * UE_DOUBLE_PI / Sphere);
		Texture->UpdateResource();
		return Texture;
	}
}
